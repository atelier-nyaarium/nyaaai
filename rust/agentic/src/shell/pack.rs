//! Commands as jobs over each caller's root.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;
use nyaaai_contract::number::number_text;
use nyaaai_contract::reminder::{collapsed_line, neutralize_tags, reminder_block};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::shell::{
    JobEndKind, JobStateKind, JobStatus, ListJobsInput, ListJobsOutput, ListedJob, ReadJobInput,
    ReadJobOutput, RunCommandInput, RunCommandOutput, SetJobRemindersInput, SetJobRemindersOutput,
    ShownLines, StopJobInput, WriteJobInput,
};
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::shapes::tool::{ToolFailure, ToolOutcome};
use nyaaai_contract::text::{slice_text, text_length};
use nyaaai_contract::time::{Scheduled, Scheduler};
use nyaaai_process::env::Env;
use nyaaai_process::folder::{Folder, FolderFault};
use nyaaai_process::jobs::{
    InputState, Job, JobEnd, JobOutput, JobOwner, JobRefused, JobStart, JobState, Jobs,
};
use nyaaai_process::shell::Shell;
use nyaaai_process::spawn::Stdin;
use nyaaai_process::threads::lock;

use super::lines::{
    CursorRead, Row, cursor_rows, fitted_rows, numbered_text, plain_text, shown_span,
};
use super::listings;
use crate::files::grep::{LineFinder, line_finder};
use crate::prompts::{
    SHELL_INPUT_CLOSED_FIX, SHELL_LAUNCH_FAILED, SHELL_LAUNCH_FAILED_FIX, SHELL_LIST_JOBS,
    SHELL_STOP_JOB, SHELL_TOO_MANY_REMINDERS_FIX, SHELL_UNCONTAINED, SHELL_UNCONTAINED_FIX,
    SHELL_UNKNOWN_JOB_FIX, shell_input_closed, shell_read_job, shell_run_command,
    shell_set_job_reminders, shell_too_many_reminders, shell_unknown_job, shell_write_job,
};
use crate::tools::declare::{Handler, Traits, declared, tool_handler};
use crate::tools::paths::{io_failed, missing, not_folder, unresolved_refusal};
use crate::tools::render::rendered;
use crate::tools::tool::{Declared, Invocation, Ran, Thrown, Tool};

////////////////////////////////
//  Interfaces & Types

/// Missing caps use defaults.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShellCaps {
    /// `wait` of `run_command` when not given.
    pub wait_seconds: Option<u64>,
    /// Longest `wait`.
    pub max_wait_seconds: Option<u64>,
    /// `wait` of `write_job` when not given.
    pub write_wait_seconds: Option<u64>,
    /// `limit` when not given.
    pub lines: Option<u64>,
    /// `reminders` of `run_command` when not given.
    pub reminders_seconds: Option<u64>,
    /// Least `reminders` above 0.
    pub min_reminders_seconds: Option<u64>,
    /// Most unended jobs with reminders on, per owner.
    pub reminder_jobs: Option<u64>,
    /// Most characters of one rendered reminder.
    pub reminder_chars: Option<u64>,
}

/// What a command changed among the tracked files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriftSeen {
    Changed(Vec<String>),
    Unread,
}

/// Asked after a command.
pub type DriftAfter = Arc<dyn Fn() -> BoxFuture<'static, Result<DriftSeen, Thrown>> + Send + Sync>;

/// Asked before a command for its after.
pub type DriftBegin<C> =
    Arc<dyn Fn(&C) -> BoxFuture<'static, Result<DriftAfter, Thrown>> + Send + Sync>;

/// Posts a job's progress or end reminder.
pub type Remind = Arc<dyn Fn(&Job, &Reminder) + Send + Sync>;

/// The caller's root.
pub type RootOf<C> = Arc<dyn Fn(&C) -> Arc<dyn Folder> + Send + Sync>;

/// `C` is host application context.
#[derive(Clone)]
pub struct ShellPorts<C> {
    pub folder: RootOf<C>,
    pub jobs: Arc<Jobs>,
    /// Its `owner` alone decides whose job is whose.
    pub owner: Arc<dyn Fn(&C) -> JobOwner + Send + Sync>,
    /// A command's whole environment.
    pub env: Arc<dyn Fn(&C) -> Env + Send + Sync>,
    pub shell: Shell,
    /// Runs the waits and reminder timers, and is the clock of each status.
    pub scheduler: Arc<dyn Scheduler>,
    pub caps: ShellCaps,
    /// Called before a command; its answer after.
    pub drift: Option<DriftBegin<C>>,
    /// Posts a job's progress or end reminder.
    pub remind: Option<Remind>,
}

pub struct ShellPack<C> {
    pub tools: Vec<Arc<dyn Tool<C>>>,
    /// For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`.
    pub ended: Arc<dyn Fn(&Job) + Send + Sync>,
}

/// Tool listings.
pub struct ShellDescriptors {
    pub run_command: Declared,
    pub read_job: Declared,
    pub write_job: Declared,
    pub stop_job: Declared,
    pub list_jobs: Declared,
    pub set_job_reminders: Declared,
}

#[derive(Debug, Clone, Copy)]
struct Caps {
    wait_seconds: u64,
    max_wait_seconds: u64,
    write_wait_seconds: u64,
    lines: usize,
    reminders_seconds: u64,
    min_reminders_seconds: u64,
    reminder_jobs: u64,
    reminder_chars: u64,
}

/// One job's progress reminders.
struct Watch {
    /// Seconds, 0 off.
    interval: u64,
    mute: Option<String>,
    finder: Option<Arc<LineFinder>>,
    timer: Option<Scheduled>,
    /// A timer armed under an earlier one is stale.
    generation: u64,
}

impl Watch {
    fn new(interval: u64, mute: Option<String>, finder: Option<Arc<LineFinder>>) -> Self {
        Self {
            interval,
            mute,
            finder,
            timer: None,
            generation: 0,
        }
    }
}

/// One job's state. Changed only under its lock, under which only `jobs` and the clock are
/// read. `remind`, `schedule` and a timer's cancel come after.
struct JobRecord {
    /// Next line to show. Moves forward only.
    cursor: u64,
    watch: Watch,
    /// Waiting calls that take its end.
    waiting: usize,
    /// The end is a waiting call's to answer.
    held_end: bool,
    /// `ended` was told, or the job had ended when the record was made.
    ended: bool,
    /// Reminders not yet delivered, oldest first.
    queue: VecDeque<(Job, Reminder)>,
    /// A thread is delivering.
    posting: bool,
}

impl JobRecord {
    fn new(watch: Watch, waiting: usize, ended: bool) -> Self {
        Self {
            cursor: 1,
            watch,
            waiting,
            held_end: false,
            ended,
            queue: VecDeque::new(),
            posting: false,
        }
    }
}

type Held = Arc<Mutex<JobRecord>>;

/// One call on a job, until its answer. Dropped unanswered, it ends as a cancel does.
struct Claim<'a, C: Clone + Send + Sync + 'static> {
    pack: &'a Pack<C>,
    id: &'a str,
    /// Its own command: stopped when unanswered.
    stops: bool,
    /// Counted among the calls waiting on the job.
    waits: bool,
    answered: bool,
}

impl<C: Clone + Send + Sync + 'static> Claim<'_, C> {
    /// A cancelled call answers nothing. Returns whether the call was counted, so the answer's
    /// own step gives the count back and no end lands between the two.
    fn close(mut self, cancel: &CancelToken) -> Result<bool, Thrown> {
        if cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        self.answered = true;
        Ok(std::mem::take(&mut self.waits))
    }
}

impl<C: Clone + Send + Sync + 'static> Drop for Claim<'_, C> {
    fn drop(&mut self) {
        if !self.answered && self.stops {
            self.pack.ports.jobs.request_stop(self.id);
        }
        if self.waits {
            self.pack.abandoned(self.id);
        }
    }
}

/// One start in flight that counts against the reminder cap.
struct StartHold<'a> {
    starts: &'a Mutex<BTreeMap<String, usize>>,
    /// None once given back.
    owner: Option<String>,
}

impl StartHold<'_> {
    /// Gives the count back under a `starts` lock the caller holds.
    fn release_in(mut self, starts: &mut BTreeMap<String, usize>) {
        if let Some(owner) = self.owner.take() {
            give_back(starts, &owner);
        }
    }
}

impl Drop for StartHold<'_> {
    fn drop(&mut self) {
        if let Some(owner) = self.owner.take() {
            give_back(&mut lock(self.starts), &owner);
        }
    }
}

fn give_back(starts: &mut BTreeMap<String, usize>, owner: &str) {
    if let Some(count) = starts.get_mut(owner) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            starts.remove(owner);
        }
    }
}

struct Pack<C> {
    ports: ShellPorts<C>,
    caps: Caps,
    descriptors: ShellDescriptors,
    /// Per job id. Held only to find, add or drop a record.
    records: Mutex<BTreeMap<String, Held>>,
    /// Starts in flight that want reminders, per owner.
    starts: Mutex<BTreeMap<String, usize>>,
    /// This pack, for timer callbacks.
    me: OnceLock<Weak<Pack<C>>>,
}

////////////////////////////////
//  Constants

pub const SHELL_WAIT_SECONDS: u64 = 30;
pub const SHELL_MAX_WAIT_SECONDS: u64 = 600;
pub const SHELL_WRITE_WAIT_SECONDS: u64 = 2;
pub const SHELL_LINES: u64 = 500;
pub const SHELL_REMINDERS_SECONDS: u64 = 600;
pub const SHELL_MIN_REMINDERS_SECONDS: u64 = 60;
pub const SHELL_REMINDER_JOBS: u64 = 8;
pub const SHELL_REMINDER_CHARS: u64 = 8_000;

const RUNS_ALONE: Traits = Traits {
    read_only: false,
    concurrent: false,
    restores: false,
};

const CONCURRENT: Traits = Traits {
    read_only: false,
    concurrent: true,
    restores: false,
};

/// Tags escaped in a reminder's output.
const OUTPUT_TAGS: [&str; 2] = ["output", "job"];

////////////////////////////////
//  Functions & Helpers

fn failure(code: &str, message: String, fix: &str) -> ToolFailure {
    ToolFailure {
        code: code.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

fn counted(value: u64) -> String {
    number_text(value as f64)
}

pub fn too_many_reminders(count: usize) -> ToolFailure {
    failure(
        "tooManyReminders",
        shell_too_many_reminders(&counted(count as u64)),
        SHELL_TOO_MANY_REMINDERS_FIX,
    )
}

pub fn launch_failed() -> ToolFailure {
    failure(
        "launchFailed",
        SHELL_LAUNCH_FAILED.to_owned(),
        SHELL_LAUNCH_FAILED_FIX,
    )
}

pub fn uncontained() -> ToolFailure {
    failure(
        "uncontained",
        SHELL_UNCONTAINED.to_owned(),
        SHELL_UNCONTAINED_FIX,
    )
}

pub fn unknown_job(job: &str) -> ToolFailure {
    failure("unknownJob", shell_unknown_job(job), SHELL_UNKNOWN_JOB_FIX)
}

pub fn input_closed(job: &str) -> ToolFailure {
    failure(
        "inputClosed",
        shell_input_closed(job),
        SHELL_INPUT_CLOSED_FIX,
    )
}

/// Listings for `shell`, with the caps' numbers.
pub fn shell_descriptors(shell: &str, caps: ShellCaps) -> ShellDescriptors {
    let resolved = Caps::of(caps);
    let wait = counted(resolved.wait_seconds);
    let max_wait = counted(resolved.max_wait_seconds);
    let write_wait = counted(resolved.write_wait_seconds);
    let reminders = counted(resolved.reminders_seconds);
    let min_reminders = counted(resolved.min_reminders_seconds);
    let limit = counted(resolved.lines as u64);
    ShellDescriptors {
        run_command: declared(
            "run_command",
            &shell_run_command(shell, &wait, &max_wait, &reminders, &min_reminders),
            listings::run_command::INPUT,
            listings::run_command::OUTPUT,
            RUNS_ALONE,
        ),
        read_job: declared(
            "read_job",
            &shell_read_job(&limit, &max_wait),
            listings::read_job::INPUT,
            listings::read_job::OUTPUT,
            CONCURRENT,
        ),
        write_job: declared(
            "write_job",
            &shell_write_job(&write_wait, &max_wait),
            listings::write_job::INPUT,
            listings::write_job::OUTPUT,
            RUNS_ALONE,
        ),
        stop_job: declared(
            "stop_job",
            SHELL_STOP_JOB,
            listings::stop_job::INPUT,
            listings::stop_job::OUTPUT,
            RUNS_ALONE,
        ),
        list_jobs: declared(
            "list_jobs",
            SHELL_LIST_JOBS,
            listings::list_jobs::INPUT,
            listings::list_jobs::OUTPUT,
            CONCURRENT,
        ),
        set_job_reminders: declared(
            "set_job_reminders",
            &shell_set_job_reminders(&min_reminders),
            listings::set_job_reminders::INPUT,
            listings::set_job_reminders::OUTPUT,
            RUNS_ALONE,
        ),
    }
}

/// The listings with fixed slots, for generated Rust.
pub static SHELL_DESCRIPTORS: std::sync::LazyLock<ShellDescriptors> =
    std::sync::LazyLock::new(|| shell_descriptors("sh", ShellCaps::default()));

fn end_fields(end: Option<JobEnd>) -> (Option<JobEndKind>, Option<i64>, Option<i64>) {
    match end {
        Some(JobEnd::Exited { code }) => (Some(JobEndKind::Exited), code.map(i64::from), None),
        Some(JobEnd::Signaled { signal }) => {
            (Some(JobEndKind::Signaled), None, Some(i64::from(signal)))
        }
        Some(JobEnd::Stopped) => (Some(JobEndKind::Stopped), None, None),
        Some(JobEnd::Lost) => (Some(JobEndKind::Lost), None, None),
        None => (None, None, None),
    }
}

fn state_kind(state: JobState) -> JobStateKind {
    match state {
        JobState::Running => JobStateKind::Running,
        JobState::Stopping => JobStateKind::Stopping,
        JobState::Ended => JobStateKind::Ended,
    }
}

fn whole_seconds(ms: i64) -> u64 {
    ms.max(0).unsigned_abs() / 1000
}

/// `size` is an output read at the same moment.
fn status_of(job: &Job, now_ms: i64, size: Option<(u64, u64)>) -> JobStatus {
    let (lines, bytes) = size.unwrap_or((job.lines, job.bytes));
    let (end, code, signal) = end_fields(job.end);
    JobStatus {
        job: job.id.clone(),
        state: state_kind(job.state),
        end,
        code,
        signal,
        seconds: whole_seconds(job.ended_ms.unwrap_or(now_ms) - job.started_ms),
        quiet: (job.state != JobState::Ended)
            .then(|| whole_seconds(now_ms - job.output_ms.unwrap_or(job.started_ms))),
        lines,
        bytes,
    }
}

enum Drift {
    None,
    Unread,
    Changed(Vec<String>),
}

impl Drift {
    fn changed(&self) -> Option<Vec<String>> {
        match self {
            Self::Changed(changed) => Some(changed.clone()),
            _ => None,
        }
    }

    fn unread(&self) -> Option<()> {
        matches!(self, Self::Unread).then_some(())
    }
}

/// What a drift port saw, as answer fields.
fn drift_of(seen: DriftSeen) -> Drift {
    match seen {
        DriftSeen::Unread => Drift::Unread,
        DriftSeen::Changed(changed) if changed.is_empty() => Drift::None,
        DriftSeen::Changed(changed) => Drift::Changed(changed),
    }
}

fn fits_room(room: Option<u64>, value: &Value) -> bool {
    let Some(room) = room else {
        return true;
    };
    let outcome = ToolOutcome {
        status: CallStatus::Ok,
        value: Some(value.clone()),
        error: None,
        effect: None,
        note: None,
        issues: None,
        slots: None,
    };
    text_length(&rendered(&outcome).text) as u64 <= room
}

/// The line the output's new text starts in.
fn next_line(output: &JobOutput) -> u64 {
    if output.text.is_empty() || output.text.ends_with('\n') {
        output.lines + 1
    } else {
        output.lines.max(1)
    }
}

/// The line after a window, or after the last row kept when fitting cut it.
fn next_after(job: &Job, output: &JobOutput, page: &CursorRead, kept: &[Row]) -> u64 {
    let mut next = match kept.last() {
        Some(row) if kept.len() < page.rows.len() => row.number + 1,
        _ => page.next,
    };
    // An unfinished last line shows again while the job runs.
    if job.state != JobState::Ended {
        next = next.min(next_line(output));
    }
    next
}

impl Caps {
    fn of(caps: ShellCaps) -> Self {
        Self {
            wait_seconds: caps.wait_seconds.unwrap_or(SHELL_WAIT_SECONDS),
            max_wait_seconds: caps.max_wait_seconds.unwrap_or(SHELL_MAX_WAIT_SECONDS),
            write_wait_seconds: caps.write_wait_seconds.unwrap_or(SHELL_WRITE_WAIT_SECONDS),
            lines: caps.lines.unwrap_or(SHELL_LINES) as usize,
            reminders_seconds: caps.reminders_seconds.unwrap_or(SHELL_REMINDERS_SECONDS),
            min_reminders_seconds: caps
                .min_reminders_seconds
                .unwrap_or(SHELL_MIN_REMINDERS_SECONDS),
            reminder_jobs: caps.reminder_jobs.unwrap_or(SHELL_REMINDER_JOBS),
            reminder_chars: caps.reminder_chars.unwrap_or(SHELL_REMINDER_CHARS),
        }
    }

    /// 0 off, else at least the minimum.
    fn held_reminders(&self, seconds: u64) -> u64 {
        if seconds == 0 {
            0
        } else {
            seconds.max(self.min_reminders_seconds)
        }
    }
}

fn refused(error: ToolFailure) -> Ran {
    Ran::Failure {
        error,
        effect: None,
        slots: None,
    }
}

fn answered(value: Value) -> Ran {
    Ran::Value {
        value,
        effect: None,
        note: None,
        slots: None,
    }
}

fn unknown(id: &str) -> Ran {
    refused(unknown_job(id))
}

fn shown_lines(span: super::lines::ShownSpan) -> ShownLines {
    ShownLines {
        from: span.from,
        to: span.to,
    }
}

/// XML attribute text.
fn escaped(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// A command in a reminder: one line, cut to 40 characters when over 60.
fn command_text(command: &str) -> String {
    let flat = collapsed_line(command);
    if text_length(&flat) <= 60 {
        return flat;
    }
    format!("{}...[truncated]", slice_text(&flat, 0, 40))
}

fn state_text(state: JobState) -> &'static str {
    match state {
        JobState::Running => "running",
        JobState::Stopping => "stopping",
        JobState::Ended => "ended",
    }
}

/// A job's tag line.
fn job_tag(
    job: &Job,
    status: &JobStatus,
    start: u64,
    through: u64,
    muted: u64,
    unread: u64,
    dropped: u64,
) -> String {
    let mut parts = vec![
        format!("id=\"{}\"", escaped(&job.id)),
        format!("command=\"{}\"", escaped(&command_text(&job.command))),
        format!("state=\"{}\"", state_text(job.state)),
    ];
    if job.end.is_some() {
        let (end, code, signal) = end_fields(job.end);
        if let Some(end) = end {
            parts.push(format!("end=\"{}\"", end.as_str()));
        }
        if let Some(code) = code {
            parts.push(format!("code=\"{}\"", number_text(code as f64)));
        }
        if let Some(signal) = signal {
            parts.push(format!("signal=\"{}\"", number_text(signal as f64)));
        }
    }
    parts.push(format!("seconds=\"{}\"", counted(status.seconds)));
    if job.state != JobState::Ended
        && let Some(quiet) = status.quiet
    {
        parts.push(format!("quiet=\"{}\"", counted(quiet)));
    }
    if through >= start {
        parts.push(format!("lines=\"{start}-{through}\""));
    }
    parts.push(format!("muted=\"{}\"", counted(muted)));
    parts.push(format!("unread=\"{}\"", counted(unread)));
    if dropped > 0 {
        parts.push(format!("dropped=\"{}\"", counted(dropped)));
    }
    format!("<job {}/>", parts.join(" "))
}

/// A reminder's body.
fn body(
    job: &Job,
    status: &JobStatus,
    output: &JobOutput,
    start: u64,
    rows: &[Row],
    muted: u64,
    next: u64,
) -> Reminder {
    let last_shown = rows.last().map_or(0, |row| row.number);
    let through = (next.saturating_sub(1)).max(last_shown);
    let unread = output.lines.saturating_sub(through);
    let mut lines = Vec::new();
    if !rows.is_empty() {
        lines.push("<output>".to_owned());
        for row in rows {
            lines.push(neutralize_tags(&row.text, &OUTPUT_TAGS));
        }
        lines.push("</output>".to_owned());
    }
    lines.push(job_tag(
        job,
        status,
        start,
        through,
        muted,
        unread,
        output.dropped_lines,
    ));
    Reminder {
        key: None,
        act: None,
        next: (unread > 0).then(|| "read_job".to_owned()),
        lines,
        verbatim: Some(()),
    }
}

impl<C: Clone + Send + Sync + 'static> Pack<C> {
    fn now_ms(&self) -> i64 {
        self.ports.scheduler.now_ms()
    }

    fn root_of(&self, context: &C) -> String {
        (self.ports.folder)(context)
            .root()
            .to_string_lossy()
            .into_owned()
    }

    fn placed(&self, folder: &dyn Folder, raw: Option<&str>) -> Result<String, ToolFailure> {
        let asked = raw.unwrap_or(".");
        let path = match folder.resolve(asked) {
            Ok(path) => path,
            Err(why) => return Err(unresolved_refusal(asked, why)),
        };
        match folder.list(&path, 0) {
            Ok(_) => {
                let root = folder.root().to_string_lossy().into_owned();
                Ok(if path == "." {
                    root
                } else {
                    format!("{}{}", under_of(&root), path)
                })
            }
            Err(FolderFault::NotFolder | FolderFault::NotFile) => Err(not_folder(asked)),
            Err(FolderFault::Failed { code }) => Err(io_failed(asked, &code)),
            Err(_) => Err(missing(asked)),
        }
    }

    fn owner(&self, context: &C) -> JobOwner {
        (self.ports.owner)(context)
    }

    /// A job this caller owns.
    fn owned(&self, id: &str, call: &Invocation<C>) -> Option<Job> {
        let job = self.ports.jobs.get(id)?;
        (job.who.owner == self.owner(&call.context).owner).then_some(job)
    }

    fn cwd_of(job: &Job, root: &str) -> String {
        if job.folder == root {
            return ".".to_owned();
        }
        // Another root's job keeps its folder.
        job.folder
            .strip_prefix(&under_of(root))
            .unwrap_or(&job.folder)
            .to_owned()
    }

    fn wait_of(&self, asked: Option<u64>, most: u64) -> u64 {
        asked.unwrap_or(most).min(self.caps.max_wait_seconds)
    }

    fn record(&self, id: &str) -> Option<Held> {
        lock(&self.records).get(id).cloned()
    }

    /// The job's record, made on first use for a job started elsewhere. The map stays locked
    /// across the read, so an end told meanwhile waits and then finds the record.
    fn record_of(&self, id: &str) -> Option<Held> {
        let mut records = lock(&self.records);
        if let Some(rec) = records.get(id) {
            return Some(Arc::clone(rec));
        }
        let job = self.ports.jobs.get(id)?;
        let rec = Arc::new(Mutex::new(JobRecord::new(
            Watch::new(0, None, None),
            0,
            job.state == JobState::Ended,
        )));
        records.insert(id.to_owned(), Arc::clone(&rec));
        Some(rec)
    }

    /// Shows the job's lines from its cursor and moves it past them. The job and its output are
    /// read under the record's lock, so an answer and a reminder never take the same lines.
    /// A `counted` call gives its count back in the same step: an end it shows is its own.
    fn window<T>(
        &self,
        id: &str,
        counted: bool,
        work: impl FnOnce(u64, &Job, &JobOutput) -> (u64, T),
    ) -> Option<T> {
        let rec = self.record_of(id)?;
        let (out, armed) = {
            let mut rec = lock(&rec);
            if counted {
                rec.waiting = rec.waiting.saturating_sub(1);
                rec.held_end = false;
            }
            // The job first: its output, read after its end, is whole.
            let job = self.ports.jobs.get(id)?;
            let output = self.ports.jobs.output(id)?;
            // An end shown before `ended` is told is this answer's.
            let armed = if counted && job.state == JobState::Ended && !rec.ended {
                rec.ended = true;
                rec.watch.generation += 1;
                rec.watch.timer.take()
            } else {
                None
            };
            let (next, out) = work(rec.cursor, &job, &output);
            rec.cursor = rec.cursor.max(next);
            (out, armed)
        };
        if let Some(armed) = armed {
            armed.cancel();
        }
        Some(out)
    }

    /// Drops the record of each job gone from `jobs`.
    fn forget(&self) {
        let gone: Vec<Held> = {
            let mut records = lock(&self.records);
            let ids: Vec<String> = records
                .keys()
                .filter(|id| self.ports.jobs.get(id).is_none())
                .cloned()
                .collect();
            ids.iter().filter_map(|id| records.remove(id)).collect()
        };
        for rec in gone {
            let timer = {
                let mut rec = lock(&rec);
                rec.watch.generation += 1;
                rec.watch.timer.take()
            };
            if let Some(timer) = timer {
                timer.cancel();
            }
        }
    }

    /// Schedules the job's next reminder in place of any armed, or none when off or ended.
    fn arm(&self, id: &str) {
        let Some(rec) = self.record(id) else {
            return;
        };
        let (interval, generation, armed) = {
            let mut rec = lock(&rec);
            rec.watch.generation += 1;
            let interval = if rec.ended { 0 } else { rec.watch.interval };
            (interval, rec.watch.generation, rec.watch.timer.take())
        };
        if let Some(armed) = armed {
            armed.cancel();
        }
        if interval == 0 {
            return;
        }
        let Some(pack) = self.me.get().and_then(Weak::upgrade) else {
            return;
        };
        let held = id.to_owned();
        let ms = i64::try_from(interval.saturating_mul(1000)).unwrap_or(i64::MAX);
        let timer = self
            .ports
            .scheduler
            .schedule(ms, Box::new(move || pack.fire(&held, generation)));
        let stale = {
            let mut rec = lock(&rec);
            if rec.watch.generation == generation {
                rec.watch.timer = Some(timer);
                None
            } else {
                Some(timer)
            }
        };
        if let Some(stale) = stale {
            stale.cancel();
        }
    }

    /// One timer firing.
    fn fire(&self, id: &str, generation: u64) {
        let Some(rec) = self.record(id) else {
            return;
        };
        let running = {
            let mut rec = lock(&rec);
            if rec.watch.generation != generation || rec.watch.interval == 0 || rec.ended {
                return;
            }
            rec.watch.timer = None;
            match self.ports.jobs.get(id) {
                Some(job) if job.state != JobState::Ended => {
                    // A waiting call answers with this output. An owed reminder goes in place of a new one.
                    if rec.waiting == 0 && rec.queue.is_empty() {
                        self.draw(&mut rec, &job);
                    }
                    true
                }
                // The end posts an ended job's reminder.
                _ => false,
            }
        };
        self.drain(id);
        if running {
            self.arm(id);
        }
    }

    /// A job's reminder seconds and mute.
    fn watching(&self, id: &str) -> (u64, Option<String>) {
        self.record(id).map_or((0, None), |rec| {
            let rec = lock(&rec);
            (rec.watch.interval, rec.watch.mute.clone())
        })
    }

    /// Counts the owner's unended jobs with reminders on, but `except`.
    fn on_reminders(&self, owner: &str, except: Option<&str>) -> usize {
        self.ports
            .jobs
            .list(owner)
            .iter()
            .filter(|job| {
                job.state != JobState::Ended
                    && Some(job.id.as_str()) != except
                    && self.watching(&job.id).0 > 0
            })
            .count()
    }

    /// Delivers the job's queued reminders in order, one thread at a time and under no lock.
    /// A refused one stays owed while the job runs. An ended job keeps none.
    fn drain(&self, id: &str) {
        let Some(remind) = self.ports.remind.clone() else {
            return;
        };
        let Some(rec) = self.record(id) else {
            return;
        };
        loop {
            let (job, reminder) = {
                let mut rec = lock(&rec);
                if rec.posting {
                    return;
                }
                let Some(head) = rec.queue.front().cloned() else {
                    return;
                };
                rec.posting = true;
                head
            };
            let sent = catch_unwind(AssertUnwindSafe(|| remind(&job, &reminder))).is_ok();
            let mut rec = lock(&rec);
            rec.posting = false;
            if !sent && !rec.ended {
                return;
            }
            rec.queue.pop_front();
        }
    }

    /// A counted call leaves the job unanswered. The last one out sends a held end to a reminder.
    fn abandoned(&self, id: &str) {
        let Some(rec) = self.record(id) else {
            return;
        };
        {
            let mut rec = lock(&rec);
            rec.waiting = rec.waiting.saturating_sub(1);
            if rec.waiting > 0 || !rec.held_end {
                return;
            }
            rec.held_end = false;
            let Some(job) = self.ports.jobs.get(id) else {
                return;
            };
            self.draw(&mut rec, &job);
        }
        self.drain(id);
    }

    /// Draws the job's next reminder into its queue and moves its cursor past the lines taken.
    /// `job` stands in when the job is gone.
    fn draw(&self, rec: &mut JobRecord, job: &Job) {
        if self.ports.remind.is_none() {
            return;
        }
        let Some(output) = self.ports.jobs.output(&job.id) else {
            return;
        };
        let first = output.dropped_lines + 1;
        let start = rec.cursor.max(first);
        let page = cursor_rows(
            &output.text,
            first,
            start,
            self.caps.lines,
            None,
            rec.watch.finder.as_deref(),
        );
        let status = status_of(job, self.now_ms(), Some((output.lines, output.bytes)));
        let muted = |kept: &[Row], next: u64| -> u64 {
            let last = kept.last().map_or(0, |row| row.number);
            let through = next.saturating_sub(1).max(last);
            page.hidden_lines
                .iter()
                .filter(|line| **line >= page.start && **line <= through)
                .count() as u64
        };
        let mut fits = |kept: &[Row]| {
            let next = next_after(job, &output, &page, kept);
            let made = body(
                job,
                &status,
                &output,
                page.start,
                kept,
                muted(kept, next),
                next,
            );
            text_length(reminder_block(&made).as_str()) as u64 <= self.caps.reminder_chars
        };
        let rows = fitted_rows(&page.rows, true, &mut fits);
        let next = next_after(job, &output, &page, &rows);
        let made = body(
            job,
            &status,
            &output,
            page.start,
            &rows,
            muted(&rows, next),
            next,
        );
        rec.cursor = rec.cursor.max(next);
        rec.queue.push_back((job.clone(), made));
    }

    /// Until the job ends, `seconds` pass or the call is cancelled.
    async fn waited(&self, id: &str, seconds: Option<u64>, cancel: &CancelToken) {
        if cancel.is_cancelled() {
            return;
        }
        if let Some(done) = self.ports.jobs.done(id) {
            // The call's cancel ends it too.
            let over = cancel.child();
            let timer = seconds.map(|seconds| {
                let over = over.clone();
                let ms = i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX);
                self.ports
                    .scheduler
                    .schedule(ms, Box::new(move || over.cancel()))
            });
            let _ = over.run_until(done).await;
            if let Some(timer) = timer {
                timer.cancel();
            }
        }
    }

    /// A call on a job, whose end `ended` tells from now on. One that `waits` is counted in the
    /// same step that reads whether the job ended, so an end after the count is this call's
    /// to answer.
    fn claim<'a>(&'a self, id: &'a str, waits: bool) -> Claim<'a, C> {
        let rec = self.record_of(id);
        let counted = waits
            && rec.is_some_and(|rec| {
                let mut rec = lock(&rec);
                if rec.ended {
                    return false;
                }
                rec.waiting += 1;
                true
            });
        Claim {
            pack: self,
            id,
            stops: false,
            waits: counted,
            answered: false,
        }
    }

    /// The drift port's first read. A cancelled call goes no further.
    async fn began(&self, call: &Invocation<C>) -> Result<Option<DriftAfter>, Thrown> {
        let after = match &self.ports.drift {
            Some(begin) => call
                .cancel
                .run_until(begin(&call.context))
                .await
                .and_then(Result::ok),
            None => None,
        };
        if call.cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        Ok(after)
    }

    /// The drift port's answer, once the command was given its time.
    async fn drifted(&self, after: Option<DriftAfter>, cancel: &CancelToken) -> Drift {
        if self.ports.drift.is_none() || cancel.is_cancelled() {
            return Drift::None;
        }
        let Some(after) = after else {
            return Drift::Unread;
        };
        // A stopped run drops a call still pending.
        match cancel.run_until(after()).await {
            Some(Ok(seen)) => drift_of(seen),
            Some(Err(_)) => Drift::Unread,
            None => Drift::None,
        }
    }

    /// A job's status with the first rows of its unread window that fit. Moves the cursor past them.
    fn unread_answer(&self, id: &str, counted: bool, drift: Drift, room: Option<u64>) -> Ran {
        let Some(value) = self.window(id, counted, |cursor, job, output| {
            let first = output.dropped_lines + 1;
            let start = cursor.max(first);
            let page = cursor_rows(&output.text, first, start, self.caps.lines, None, None);
            let status = status_of(job, self.now_ms(), Some((output.lines, output.bytes)));
            let value = |rows: &[Row]| {
                RunCommandOutput {
                    job: status.job.clone(),
                    state: status.state,
                    end: status.end,
                    code: status.code,
                    signal: status.signal,
                    seconds: status.seconds,
                    quiet: status.quiet,
                    lines: status.lines,
                    bytes: status.bytes,
                    output: plain_text(rows),
                    shown: shown_lines(shown_span(rows, page.start)),
                    dropped: (output.dropped_lines > 0).then_some(output.dropped_lines),
                    changed: drift.changed(),
                    status: drift.unread(),
                }
                .encode()
            };
            let rows = fitted_rows(&page.rows, true, &mut |kept| fits_room(room, &value(kept)));
            let next = next_after(job, output, &page, &rows);
            (next, value(&rows))
        }) else {
            return unknown(id);
        };
        answered(value)
    }

    /// A job's status with its reminder settings.
    fn set_status(&self, job: &Job, interval: u64, mute: Option<String>) -> Value {
        let status = status_of(job, self.now_ms(), None);
        SetJobRemindersOutput {
            job: status.job,
            state: status.state,
            end: status.end,
            code: status.code,
            signal: status.signal,
            seconds: status.seconds,
            quiet: status.quiet,
            lines: status.lines,
            bytes: status.bytes,
            reminders: interval,
            mute,
        }
        .encode()
    }

    async fn run_command(
        &self,
        input: RunCommandInput,
        call: &Invocation<C>,
    ) -> Result<Ran, Thrown> {
        let muted = input.mute.clone().filter(|mute| !mute.is_empty());
        let finder = match &muted {
            None => None,
            Some(mute) => match line_finder(mute) {
                Ok(finder) => Some(Arc::new(finder)),
                Err(error) => return Ok(refused(error)),
            },
        };
        self.forget();
        let folder = (self.ports.folder)(&call.context);
        let place = match self.placed(folder.as_ref(), input.cwd.as_deref()) {
            Ok(folder) => folder,
            Err(error) => return Ok(refused(error)),
        };
        let interval = self
            .caps
            .held_reminders(input.reminders.unwrap_or(self.caps.reminders_seconds));
        let who = self.owner(&call.context);
        let mut held: Option<StartHold<'_>> = None;
        if interval > 0 {
            let mut starts = lock(&self.starts);
            let count =
                self.on_reminders(&who.owner, None) + starts.get(&who.owner).copied().unwrap_or(0);
            if count as u64 >= self.caps.reminder_jobs {
                return Ok(refused(too_many_reminders(count)));
            }
            *starts.entry(who.owner.clone()).or_insert(0) += 1;
            drop(starts);
            held = Some(StartHold {
                starts: &self.starts,
                owner: Some(who.owner.clone()),
            });
        }
        let after = self.began(call).await?;
        let mut args = self.ports.shell.args.clone();
        args.push(input.command.clone());
        let seconds = self.wait_of(input.wait, self.caps.wait_seconds);
        let waits = seconds > 0;
        let mut recorded: Option<String> = None;
        let started = self.ports.jobs.start(
            JobStart {
                who: who.clone(),
                command: input.command.clone(),
                folder: place,
                program: self.ports.shell.program.clone(),
                args,
                env: (self.ports.env)(&call.context),
                stdin: Some(Stdin::Pipe),
            },
            // The record and this call's wait are in before the job can end.
            |job| {
                // Under `starts`, so a cap count sees this start once.
                let mut starts = lock(&self.starts);
                let rec = Arc::clone(lock(&self.records).entry(job.id.clone()).or_insert_with(
                    || {
                        Arc::new(Mutex::new(JobRecord::new(
                            Watch::new(0, None, None),
                            0,
                            false,
                        )))
                    },
                ));
                {
                    // Another call may have named it first.
                    let mut rec = lock(&rec);
                    rec.watch.interval = interval;
                    rec.watch.mute = muted;
                    rec.watch.finder = finder;
                    rec.waiting += usize::from(waits);
                }
                recorded = Some(job.id.clone());
                // Counted by its record from here.
                if let Some(hold) = held.take() {
                    hold.release_in(&mut starts);
                }
            },
        );
        let job = match started {
            Ok(job) => job,
            Err(refusal) => {
                if let Some(id) = recorded {
                    lock(&self.records).remove(&id);
                }
                return Ok(refused(match refusal {
                    JobRefused::Uncontained => uncontained(),
                    _ => launch_failed(),
                }));
            }
        };
        let id = job.id.clone();
        let claim = Claim {
            pack: self,
            id: &id,
            stops: true,
            waits,
            answered: false,
        };
        self.arm(&id);
        if waits {
            self.waited(&id, Some(seconds), &call.cancel).await;
        }
        let drift = self.drifted(after, &call.cancel).await;
        let counted = claim.close(&call.cancel)?;
        Ok(self.unread_answer(&id, counted, drift, call.room))
    }

    async fn read_job(&self, input: ReadJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let Some(asked) = self.owned(&input.job, call) else {
            return Ok(unknown(&input.job));
        };
        let finder: Option<LineFinder> = match &input.pattern {
            None => None,
            Some(pattern) => match line_finder(pattern) {
                Ok(finder) => Some(finder),
                Err(error) => return Ok(refused(error)),
            },
        };
        // Only a read from the cursor shows the end's lines, so only it takes the end.
        let seconds = self.wait_of(input.wait, 0);
        let claim = self.claim(
            &input.job,
            seconds > 0 && input.offset.is_none() && asked.state != JobState::Ended,
        );
        if seconds > 0 && asked.state != JobState::Ended {
            self.waited(&input.job, Some(seconds), &call.cancel).await;
        }
        let counted = claim.close(&call.cancel)?;
        let limit = input.limit.unwrap_or(self.caps.lines as u64) as usize;
        let render = |job: &Job, output: &JobOutput, start: u64| -> (u64, Value) {
            let status = status_of(job, self.now_ms(), Some((output.lines, output.bytes)));
            let first = output.dropped_lines + 1;
            let page = cursor_rows(&output.text, first, start, limit, finder.as_ref(), None);
            let value = |rows: &[Row]| {
                ReadJobOutput {
                    job: status.job.clone(),
                    state: status.state,
                    end: status.end,
                    code: status.code,
                    signal: status.signal,
                    seconds: status.seconds,
                    quiet: status.quiet,
                    lines: status.lines,
                    bytes: status.bytes,
                    text: numbered_text(rows),
                    shown: shown_lines(shown_span(rows, page.start)),
                    dropped: (output.dropped_lines > 0).then_some(output.dropped_lines),
                    matches: page.matches,
                    scan_incomplete: page.scan_incomplete.then_some(()),
                }
                .encode()
            };
            let rows = fitted_rows(&page.rows, true, &mut |kept| {
                fits_room(call.room, &value(kept))
            });
            let next = next_after(job, output, &page, &rows);
            (next, value(&rows))
        };
        let value = match input.offset {
            // A peek leaves the cursor.
            Some(offset) => self.ports.jobs.get(&input.job).and_then(|job| {
                let output = self.ports.jobs.output(&input.job)?;
                Some(render(&job, &output, offset.max(output.dropped_lines + 1)).1)
            }),
            None => self.window(&input.job, counted, |cursor, job, output| {
                render(job, output, cursor.max(output.dropped_lines + 1))
            }),
        };
        Ok(value.map_or_else(|| unknown(&input.job), answered))
    }

    async fn write_job(&self, input: WriteJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let Some(asked) = self.owned(&input.job, call) else {
            return Ok(unknown(&input.job));
        };
        if asked.input != Some(InputState::Open) {
            return Ok(refused(input_closed(&input.job)));
        }
        let after = self.began(call).await?;
        if let Some(text) = &input.text
            && self.ports.jobs.write(&input.job, text) != Some(true)
        {
            return Ok(refused(input_closed(&input.job)));
        }
        if input.end.is_some() {
            self.ports.jobs.close_input(&input.job);
        }
        let seconds = self.wait_of(input.wait, self.caps.write_wait_seconds);
        let claim = self.claim(&input.job, seconds > 0);
        if seconds > 0 {
            self.waited(&input.job, Some(seconds), &call.cancel).await;
        }
        let drift = self.drifted(after, &call.cancel).await;
        let counted = claim.close(&call.cancel)?;
        Ok(self.unread_answer(&input.job, counted, drift, call.room))
    }

    async fn stop_job(&self, input: StopJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        if self.owned(&input.job, call).is_none() {
            return Ok(unknown(&input.job));
        }
        // Its answer shows no lines, so the end goes to a reminder.
        let claim = self.claim(&input.job, false);
        self.ports.jobs.request_stop(&input.job);
        self.waited(&input.job, None, &call.cancel).await;
        claim.close(&call.cancel)?;
        let Some(stopped) = self.ports.jobs.get(&input.job) else {
            return Ok(unknown(&input.job));
        };
        Ok(answered(status_of(&stopped, self.now_ms(), None).encode()))
    }

    async fn list_jobs(&self, _input: ListJobsInput, call: &Invocation<C>) -> Ran {
        let now_ms = self.now_ms();
        let root = self.root_of(&call.context);
        let listed: Vec<ListedJob> = self
            .ports
            .jobs
            .list(&self.owner(&call.context).owner)
            .iter()
            .map(|job| {
                let status = status_of(job, now_ms, None);
                let (interval, mute) = self.watching(&job.id);
                let running = job.state != JobState::Ended;
                ListedJob {
                    job: status.job,
                    state: status.state,
                    end: status.end,
                    code: status.code,
                    signal: status.signal,
                    seconds: status.seconds,
                    quiet: status.quiet,
                    lines: status.lines,
                    bytes: status.bytes,
                    command: job.command.clone(),
                    cwd: Self::cwd_of(job, &root),
                    reminders: running.then_some(interval),
                    mute: mute.filter(|_| running),
                }
            })
            .collect();
        answered(ListJobsOutput { jobs: listed }.encode())
    }

    async fn set_job_reminders(
        &self,
        input: SetJobRemindersInput,
        call: &Invocation<C>,
    ) -> Result<Ran, Thrown> {
        let Some(job) = self.owned(&input.job, call) else {
            return Ok(unknown(&input.job));
        };
        // None keeps the mute, an empty one clears it.
        let mute = match &input.mute {
            None => None,
            Some(mute) if mute.is_empty() => Some((None, None)),
            Some(mute) => match line_finder(mute) {
                Ok(finder) => Some((Some(mute.clone()), Some(Arc::new(finder)))),
                Err(error) => return Ok(refused(error)),
            },
        };
        if job.state == JobState::Ended {
            return Ok(answered(self.set_status(&job, 0, None)));
        }
        let Some(rec) = self.record_of(&input.job) else {
            return Ok(unknown(&input.job));
        };
        let reminders = input.reminders.map(|asked| self.caps.held_reminders(asked));
        // Held from the count through the write, so a start or another set counts this one.
        let starts = lock(&self.starts);
        let current = lock(&rec).watch.interval;
        if current == 0 && reminders.is_some_and(|asked| asked > 0) {
            let count = self.on_reminders(&job.who.owner, Some(&input.job))
                + starts.get(&job.who.owner).copied().unwrap_or(0);
            if count as u64 >= self.caps.reminder_jobs {
                return Ok(refused(too_many_reminders(count)));
            }
        }
        let set = {
            let mut rec = lock(&rec);
            if rec.ended {
                None
            } else {
                if let Some(asked) = reminders {
                    rec.watch.interval = asked;
                }
                if let Some((mute, finder)) = mute {
                    rec.watch.mute = mute;
                    rec.watch.finder = finder;
                }
                Some((rec.watch.interval, rec.watch.mute.clone()))
            }
        };
        drop(starts);
        let Some((interval, muted)) = set else {
            // It ended during this call.
            let now = self.ports.jobs.get(&input.job).unwrap_or(job);
            return Ok(answered(self.set_status(&now, 0, None)));
        };
        if reminders.is_some() {
            self.arm(&input.job);
        }
        // A reminder still owed goes out now, whether or not a timer comes.
        self.drain(&input.job);
        Ok(answered(self.set_status(&job, interval, muted)))
    }

    /// For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`.
    /// A job with no record was started elsewhere and never asked about: its end is not told.
    fn ended(&self, job: &Job) {
        let Some(rec) = self.record(&job.id) else {
            return;
        };
        let armed = {
            let mut rec = lock(&rec);
            // Else an answer already showed it.
            if !rec.ended {
                rec.ended = true;
                rec.watch.generation += 1;
                if rec.waiting > 0 {
                    rec.held_end = true;
                } else {
                    self.draw(&mut rec, job);
                }
            }
            rec.watch.timer.take()
        };
        if let Some(armed) = armed {
            armed.cancel();
        }
        self.drain(&job.id);
    }
}

////////////////////////////////
//  Functions

/// A folder in the root starts with it.
fn under_of(root: &str) -> String {
    if root.ends_with('/') {
        root.to_owned()
    } else {
        format!("{root}/")
    }
}

pub fn shell_pack<C: Clone + Send + Sync + 'static>(ports: ShellPorts<C>) -> ShellPack<C> {
    let caps = Caps::of(ports.caps);
    let descriptors = shell_descriptors(&ports.shell.name, ports.caps);
    let pack = Arc::new(Pack {
        ports,
        caps,
        descriptors,
        records: Mutex::new(BTreeMap::new()),
        starts: Mutex::new(BTreeMap::new()),
        me: OnceLock::new(),
    });
    let _ = pack.me.set(Arc::downgrade(&pack));
    let tools = pack_tools(Arc::clone(&pack));
    let ended = {
        let pack = Arc::clone(&pack);
        Arc::new(move |job: &Job| pack.ended(job)) as Arc<dyn Fn(&Job) + Send + Sync>
    };
    ShellPack { tools, ended }
}

fn pack_tools<C: Clone + Send + Sync + 'static>(pack: Arc<Pack<C>>) -> Vec<Arc<dyn Tool<C>>> {
    let descriptors = &pack.descriptors;
    let rows: Vec<(Declared, Handler<Pack<C>, C>)> = vec![
        (
            descriptors.run_command.clone(),
            tool_handler!(run_command, RunCommandInput),
        ),
        (
            descriptors.read_job.clone(),
            tool_handler!(read_job, ReadJobInput),
        ),
        (
            descriptors.write_job.clone(),
            tool_handler!(write_job, WriteJobInput),
        ),
        (
            descriptors.stop_job.clone(),
            tool_handler!(stop_job, StopJobInput),
        ),
        (
            descriptors.list_jobs.clone(),
            tool_handler!(list_jobs, ListJobsInput),
        ),
        (
            descriptors.set_job_reminders.clone(),
            tool_handler!(set_job_reminders, SetJobRemindersInput),
        ),
    ];
    crate::tools::declare::pack_tools(pack, rows)
}
