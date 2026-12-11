//! Commands as jobs over one root.

use std::collections::{BTreeMap, BTreeSet};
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

/// `C` is host application context.
#[derive(Clone)]
pub struct ShellPorts<C> {
    pub folder: Arc<dyn Folder>,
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

#[derive(Default)]
struct Waits {
    /// Calls waiting, counted per job id.
    waiting: BTreeMap<String, usize>,
    /// Ended jobs whose end a waiting call is to answer.
    held: BTreeSet<String>,
}

/// One job's progress reminders.
struct Watch {
    /// Seconds, 0 off.
    interval: u64,
    mute: Option<String>,
    finder: Option<Arc<LineFinder>>,
    timer: Option<Scheduled>,
    generation: u64,
}

/// One call on a job, until its answer. Dropped unanswered, it ends as a cancel does.
struct Open<'a, C: Clone + Send + Sync + 'static> {
    waits: &'a Mutex<Waits>,
    jobs: &'a Jobs,
    pack: &'a Pack<C>,
    id: &'a str,
    /// Its own command: stopped when unanswered.
    stops: bool,
    closed: bool,
}

impl<C: Clone + Send + Sync + 'static> Open<'_, C> {
    /// A cancelled call answers nothing.
    fn close(mut self, cancel: &CancelToken) -> Result<(), Thrown> {
        if cancel.is_cancelled() {
            return Err("cancelled".into());
        }
        self.closed = true;
        lock(self.waits).held.remove(self.id);
        Ok(())
    }
}

impl<C: Clone + Send + Sync + 'static> Drop for Open<'_, C> {
    /// Stops its command. An end held for it goes to a reminder.
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        if self.stops {
            self.jobs.request_stop(self.id);
        }
        let was_held = lock(self.waits).held.remove(self.id);
        if was_held && let Some(job) = self.jobs.get(self.id) {
            self.pack.post(&job, false);
        }
    }
}

/// One waiting call in the count.
struct Waiting<'a> {
    waits: &'a Mutex<Waits>,
    id: &'a str,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut waits = lock(self.waits);
        if let Some(count) = waits.waiting.get_mut(self.id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                waits.waiting.remove(self.id);
            }
        }
    }
}

/// One start in flight that counts against the reminder cap.
struct StartHold<'a> {
    starts: &'a Mutex<BTreeMap<String, usize>>,
    owner: String,
}

impl Drop for StartHold<'_> {
    fn drop(&mut self) {
        let mut starts = lock(self.starts);
        if let Some(count) = starts.get_mut(&self.owner) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                starts.remove(&self.owner);
            }
        }
    }
}

struct Pack<C> {
    ports: ShellPorts<C>,
    caps: Caps,
    descriptors: ShellDescriptors,
    waits: Mutex<Waits>,
    /// Next line to show, per job.
    cursors: Mutex<BTreeMap<String, u64>>,
    /// Progress reminders, per job.
    watches: Mutex<BTreeMap<String, Watch>>,
    /// Jobs whose end came before their watch, by id.
    early: Mutex<BTreeSet<String>>,
    /// Starts in flight that want reminders, per owner.
    starts: Mutex<BTreeMap<String, usize>>,
    /// The folder's root.
    root: String,
    /// A folder in the root starts with it.
    under: String,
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

    fn placed(&self, raw: Option<&str>) -> Result<String, ToolFailure> {
        let asked = raw.unwrap_or(".");
        let path = match self.ports.folder.resolve(asked) {
            Ok(path) => path,
            Err(why) => return Err(unresolved_refusal(asked, why)),
        };
        match self.ports.folder.list(&path, 0) {
            Ok(_) => Ok(if path == "." {
                self.root.clone()
            } else {
                format!("{}{}", self.under, path)
            }),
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

    fn cwd_of(&self, job: &Job) -> String {
        if job.folder == self.root {
            return ".".to_owned();
        }
        // Another root's job keeps its folder.
        job.folder
            .strip_prefix(&self.under)
            .unwrap_or(&job.folder)
            .to_owned()
    }

    fn wait_of(&self, asked: Option<u64>, most: u64) -> u64 {
        asked.unwrap_or(most).min(self.caps.max_wait_seconds)
    }

    /// Holds the job's cursor from the read through the store, so a reminder and an answer
    /// can never take the same window, nor a later write move the cursor back. The output is
    /// read under the lock, so its clamp never pulls the cursor behind a newer post.
    fn holding_cursor<T>(
        &self,
        id: &str,
        work: impl FnOnce(u64, &JobOutput) -> (u64, T),
    ) -> Option<T> {
        let mut cursors = lock(&self.cursors);
        let output = self.ports.jobs.output(id)?;
        let start = cursors.get(id).copied().unwrap_or(1);
        let (next, out) = work(start, &output);
        cursors.insert(id.to_owned(), next);
        Some(out)
    }

    /// Drops the cursor, watch and early end of each job gone from `jobs`.
    fn forget(&self) {
        lock(&self.cursors).retain(|id, _| self.ports.jobs.get(id).is_some());
        lock(&self.early).retain(|id| self.ports.jobs.get(id).is_some());
        let gone: Vec<String> = lock(&self.watches)
            .keys()
            .filter(|id| self.ports.jobs.get(id).is_none())
            .cloned()
            .collect();
        for id in gone {
            self.disarm(&id);
            lock(&self.watches).remove(&id);
        }
    }

    fn disarm(&self, id: &str) {
        let mut watches = lock(&self.watches);
        if let Some(watch) = watches.get_mut(id)
            && let Some(timer) = watch.timer.take()
        {
            timer.cancel();
        }
    }

    /// Schedules the job's next reminder.
    fn arm(&self, id: &str) {
        let (interval, generation) = {
            let mut watches = lock(&self.watches);
            let Some(watch) = watches.get_mut(id) else {
                return;
            };
            if watch.interval == 0 {
                return;
            }
            if let Some(timer) = watch.timer.take() {
                timer.cancel();
            }
            watch.generation += 1;
            (watch.interval, watch.generation)
        };
        let Some(pack) = self.me.get().and_then(Weak::upgrade) else {
            return;
        };
        let held = id.to_owned();
        let ms = i64::try_from(interval.saturating_mul(1000)).unwrap_or(i64::MAX);
        let timer = self
            .ports
            .scheduler
            .schedule(ms, Box::new(move || pack.fire(&held, generation)));
        let mut watches = lock(&self.watches);
        if let Some(watch) = watches.get_mut(id)
            && watch.generation == generation
        {
            watch.timer = Some(timer);
        }
    }

    /// One timer firing.
    fn fire(&self, id: &str, generation: u64) {
        {
            let mut watches = lock(&self.watches);
            let Some(watch) = watches.get_mut(id) else {
                return;
            };
            if watch.interval == 0 || watch.generation != generation {
                return;
            }
            watch.timer = None;
        }
        let Some(job) = self.ports.jobs.get(id) else {
            lock(&self.watches).remove(id);
            return;
        };
        // The end posts an ended job's reminder. The watch stays for its mute.
        if job.state == JobState::Ended {
            return;
        }
        // A waiting call answers with this output.
        if lock(&self.waits).waiting.get(id).copied().unwrap_or(0) > 0 {
            self.arm(id);
            return;
        }
        self.post(&job, true);
        if self
            .ports
            .jobs
            .get(id)
            .is_some_and(|now| now.state != JobState::Ended)
        {
            self.arm(id);
        }
    }

    /// Most unended jobs with reminders on, per owner.
    fn on_reminders(&self, owner: &str, except: Option<&str>) -> usize {
        let watches = lock(&self.watches);
        self.ports
            .jobs
            .list(owner)
            .iter()
            .filter(|job| {
                job.state != JobState::Ended
                    && Some(job.id.as_str()) != except
                    && watches.get(&job.id).is_some_and(|watch| watch.interval > 0)
            })
            .count()
    }

    /// Posts the job's next reminder. The cursor moves first, and the port is called outside the lock.
    /// `running_only` skips a job that ended before this fire took the cursor.
    fn post(&self, job: &Job, running_only: bool) {
        let Some(remind) = self.ports.remind.clone() else {
            return;
        };
        let Some((before, next, made)) = self.take_reminder(job, running_only) else {
            return;
        };
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| remind(job, &made))).is_err() {
            // Undo only if nothing moved the cursor since.
            let mut cursors = lock(&self.cursors);
            if cursors.get(&job.id).copied() == Some(next) {
                cursors.insert(job.id.clone(), before);
            }
        }
    }

    /// Reads the job's cursor, renders the next reminder and stores the new cursor under one lock,
    /// so a reminder and an answer never take the same window. The output is read under it too.
    fn take_reminder(&self, job: &Job, running_only: bool) -> Option<(u64, u64, Reminder)> {
        let mut cursors = lock(&self.cursors);
        let output = self.ports.jobs.output(&job.id)?;
        let before = cursors.get(&job.id).copied().unwrap_or(1);
        if running_only
            && self
                .ports
                .jobs
                .get(&job.id)
                .is_none_or(|now| now.state == JobState::Ended)
        {
            return None;
        }
        let first = output.dropped_lines + 1;
        let start = before.max(first);
        let finder = lock(&self.watches)
            .get(&job.id)
            .and_then(|watch| watch.finder.clone());
        let page = cursor_rows(
            &output.text,
            first,
            start,
            self.caps.lines,
            None,
            finder.as_deref(),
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
        cursors.insert(job.id.clone(), next);
        Some((before, next, made))
    }

    /// Counted until dropped, a dropped call included.
    fn waiting<'a>(&'a self, id: &'a str) -> Waiting<'a> {
        let mut waits = lock(&self.waits);
        *waits.waiting.entry(id.to_owned()).or_insert(0) += 1;
        Waiting {
            waits: &self.waits,
            id,
        }
    }

    /// Until the job ends, `seconds` pass or the call is cancelled.
    async fn waited(&self, id: &str, seconds: Option<u64>, cancel: &CancelToken) {
        if cancel.is_cancelled() {
            return;
        }
        let _waiting = self.waiting(id);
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

    /// A call on a job. `stops` marks the call that started it.
    fn open<'a>(&'a self, id: &'a str, stops: bool) -> Open<'a, C> {
        Open {
            waits: &self.waits,
            jobs: &self.ports.jobs,
            pack: self,
            id,
            stops,
            closed: false,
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
    fn unread_answer(&self, id: &str, drift: Drift, room: Option<u64>) -> Ran {
        let Some(job) = self.ports.jobs.get(id) else {
            return unknown(id);
        };
        let Some(value) = self.holding_cursor(id, |cursor, output| {
            let first = output.dropped_lines + 1;
            let start = cursor.max(first);
            let page = cursor_rows(&output.text, first, start, self.caps.lines, None, None);
            let status = status_of(&job, self.now_ms(), Some((output.lines, output.bytes)));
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
            let next = next_after(&job, output, &page, &rows);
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
        let place = match self.placed(input.cwd.as_deref()) {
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
                owner: who.owner.clone(),
            });
        }
        let after = self.began(call).await?;
        let mut args = self.ports.shell.args.clone();
        args.push(input.command.clone());
        let started = self.ports.jobs.start(JobStart {
            who: who.clone(),
            command: input.command.clone(),
            folder: place,
            program: self.ports.shell.program.clone(),
            args,
            env: (self.ports.env)(&call.context),
            stdin: Some(Stdin::Pipe),
        });
        let job = match started {
            Ok(job) => job,
            Err(JobRefused::Uncontained) => return Ok(refused(uncontained())),
            Err(_) => return Ok(refused(launch_failed())),
        };
        let id = job.id.clone();
        lock(&self.watches).insert(
            id.clone(),
            Watch {
                interval,
                mute: muted,
                finder,
                timer: None,
                generation: 0,
            },
        );
        // The watch is in: a start in flight no longer counts.
        drop(held);
        let early = lock(&self.early).remove(&id);
        let ended_now = self
            .ports
            .jobs
            .get(&id)
            .is_some_and(|now| now.state == JobState::Ended);
        let seconds = self.wait_of(input.wait, self.caps.wait_seconds);
        // The end came before the watch: a call that will not wait posts it now.
        if early {
            if seconds == 0
                && let Some(now) = self.ports.jobs.get(&id)
            {
                self.post(&now, false);
            }
        } else if !ended_now {
            self.arm(&id);
        }
        let open = self.open(&id, true);
        if early && seconds > 0 {
            // The end came before the watch: this call's answer consumes it, or its cancel posts it.
            lock(&self.waits).held.insert(id.clone());
        }
        if seconds > 0 {
            self.waited(&id, Some(seconds), &call.cancel).await;
        }
        let drift = self.drifted(after, &call.cancel).await;
        open.close(&call.cancel)?;
        Ok(self.unread_answer(&id, drift, call.room))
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
        let seconds = self.wait_of(input.wait, 0);
        if seconds > 0 && asked.state != JobState::Ended {
            let open = self.open(&input.job, false);
            self.waited(&input.job, Some(seconds), &call.cancel).await;
            open.close(&call.cancel)?;
        }
        let Some(job) = self.ports.jobs.get(&input.job) else {
            return Ok(unknown(&input.job));
        };
        let limit = input.limit.unwrap_or(self.caps.lines as u64) as usize;
        let render = |output: &JobOutput, start: u64| -> (u64, Value) {
            let status = status_of(&job, self.now_ms(), Some((output.lines, output.bytes)));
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
            let next = next_after(&job, output, &page, &rows);
            (next, value(&rows))
        };
        let value = match input.offset {
            Some(offset) => {
                let Some(output) = self.ports.jobs.output(&input.job) else {
                    return Ok(unknown(&input.job));
                };
                render(&output, offset.max(output.dropped_lines + 1)).1
            }
            None => {
                let Some(value) = self.holding_cursor(&input.job, |cursor, output| {
                    render(output, cursor.max(output.dropped_lines + 1))
                }) else {
                    return Ok(unknown(&input.job));
                };
                value
            }
        };
        Ok(answered(value))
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
        let open = self.open(&input.job, false);
        let seconds = self.wait_of(input.wait, self.caps.write_wait_seconds);
        if seconds > 0 {
            self.waited(&input.job, Some(seconds), &call.cancel).await;
        }
        let drift = self.drifted(after, &call.cancel).await;
        open.close(&call.cancel)?;
        Ok(self.unread_answer(&input.job, drift, call.room))
    }

    async fn stop_job(&self, input: StopJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        if self.owned(&input.job, call).is_none() {
            return Ok(unknown(&input.job));
        }
        self.ports.jobs.request_stop(&input.job);
        let open = self.open(&input.job, false);
        self.waited(&input.job, None, &call.cancel).await;
        open.close(&call.cancel)?;
        let Some(stopped) = self.ports.jobs.get(&input.job) else {
            return Ok(unknown(&input.job));
        };
        Ok(answered(status_of(&stopped, self.now_ms(), None).encode()))
    }

    async fn list_jobs(&self, _input: ListJobsInput, call: &Invocation<C>) -> Ran {
        let now_ms = self.now_ms();
        let listed: Vec<ListedJob> = self
            .ports
            .jobs
            .list(&self.owner(&call.context).owner)
            .iter()
            .map(|job| {
                let status = status_of(job, now_ms, None);
                let watch = lock(&self.watches)
                    .get(&job.id)
                    .map(|watch| (watch.interval, watch.mute.clone()));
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
                    cwd: self.cwd_of(job),
                    reminders: running.then(|| watch.as_ref().map_or(0, |held| held.0)),
                    mute: if running {
                        watch.and_then(|held| held.1)
                    } else {
                        None
                    },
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
        let (current, current_mute, current_finder) = {
            let watches = lock(&self.watches);
            match watches.get(&input.job) {
                Some(watch) => (watch.interval, watch.mute.clone(), watch.finder.clone()),
                None => (0, None, None),
            }
        };
        let mut next_mute = current_mute.clone();
        let mut next_finder = current_finder;
        if let Some(mute) = &input.mute {
            if mute.is_empty() {
                next_mute = None;
                next_finder = None;
            } else {
                match line_finder(mute) {
                    Ok(finder) => {
                        next_mute = Some(mute.clone());
                        next_finder = Some(Arc::new(finder));
                    }
                    Err(error) => return Ok(refused(error)),
                }
            }
        }
        if job.state == JobState::Ended {
            return Ok(answered(self.set_status(&job, 0, None)));
        }
        let mut interval = current;
        if let Some(asked) = input.reminders {
            let asked = self.caps.held_reminders(asked);
            if asked > 0 && current == 0 {
                let starts = lock(&self.starts);
                let count = self.on_reminders(&job.who.owner, Some(&input.job))
                    + starts.get(&job.who.owner).copied().unwrap_or(0);
                if count as u64 >= self.caps.reminder_jobs {
                    return Ok(refused(too_many_reminders(count)));
                }
            }
            interval = asked;
        }
        {
            let mut watches = lock(&self.watches);
            let watch = watches.entry(input.job.clone()).or_insert(Watch {
                interval: 0,
                mute: None,
                finder: None,
                timer: None,
                generation: 0,
            });
            watch.interval = interval;
            watch.mute = next_mute.clone();
            watch.finder = next_finder;
        }
        if input.reminders.is_some() {
            self.disarm(&input.job);
            if interval > 0 {
                self.arm(&input.job);
            }
        }
        Ok(answered(self.set_status(&job, interval, next_mute)))
    }

    /// For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`,
    /// once its watch is in. An end before the watch is recorded for `run_command`.
    fn ended(&self, job: &Job) {
        self.disarm(&job.id);
        let watched = lock(&self.watches).contains_key(&job.id);
        if !watched {
            lock(&self.early).insert(job.id.clone());
        }
        let held = {
            let mut waits = lock(&self.waits);
            let waiting = waits.waiting.get(&job.id).copied().unwrap_or(0);
            if waiting > 0 {
                waits.held.insert(job.id.clone());
            }
            waiting > 0
        };
        if !held && watched {
            self.post(job, false);
        }
    }
}

////////////////////////////////
//  Functions

pub fn shell_pack<C: Clone + Send + Sync + 'static>(ports: ShellPorts<C>) -> ShellPack<C> {
    let caps = Caps::of(ports.caps);
    let descriptors = shell_descriptors(&ports.shell.name, ports.caps);
    let root = ports.folder.root().to_string_lossy().into_owned();
    let under = if root.ends_with('/') {
        root.clone()
    } else {
        format!("{root}/")
    };
    let pack = Arc::new(Pack {
        ports,
        caps,
        descriptors,
        waits: Mutex::new(Waits::default()),
        cursors: Mutex::new(BTreeMap::new()),
        watches: Mutex::new(BTreeMap::new()),
        early: Mutex::new(BTreeSet::new()),
        starts: Mutex::new(BTreeMap::new()),
        root,
        under,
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
