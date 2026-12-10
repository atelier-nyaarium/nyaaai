//! Commands as jobs over one root.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;
use nyaaai_contract::number::number_text;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::files::GrepMode;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::shell::{
    JobEndKind, JobStateKind, JobStatus, ListJobsInput, ListJobsOutput, ListedJob, ReadJobInput,
    ReadJobOutput, RunCommandInput, RunCommandOutput, ShownLines, StopJobInput, WriteJobInput,
};
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::shapes::tool::{ToolFailure, ToolOutcome};
use nyaaai_contract::text::text_length;
use nyaaai_contract::time::Scheduler;
use nyaaai_process::env::Env;
use nyaaai_process::folder::{Folder, FolderFault};
use nyaaai_process::jobs::{
    InputState, Job, JobEnd, JobOutput, JobOwner, JobRefused, JobStart, JobState, Jobs,
};
use nyaaai_process::shell::Shell;
use nyaaai_process::spawn::Stdin;
use nyaaai_process::threads::lock;

use super::lines::{
    LineQuery, Row, fitted_rows, numbered_text, picked_rows, plain_text, shown_span,
};
use super::listings;
use crate::files::grep::{LineFinder, line_finder};
use crate::prompts::{
    SHELL_END_LOST, SHELL_END_STOPPED, SHELL_INPUT_CLOSED_FIX, SHELL_LAUNCH_FAILED,
    SHELL_LAUNCH_FAILED_FIX, SHELL_LIST_JOBS, SHELL_NO_INPUT_FIX, SHELL_STOP_JOB,
    SHELL_TOO_MANY_JOBS_FIX, SHELL_UNCONTAINED, SHELL_UNCONTAINED_FIX, SHELL_UNKNOWN_JOB_FIX,
    shell_end_exited, shell_end_signaled, shell_input_closed, shell_job_ended, shell_job_output,
    shell_no_input, shell_read_job, shell_run_command, shell_too_many_jobs, shell_unknown_job,
    shell_write_job,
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

/// Posts the reminder of an end no call answered.
pub type Remind = Arc<dyn Fn(&Job, &Reminder) + Send + Sync>;

/// `C` is host context.
#[derive(Clone)]
pub struct ShellPorts<C> {
    pub folder: Arc<dyn Folder>,
    pub jobs: Arc<Jobs>,
    /// Its `owner` alone decides whose job is whose.
    pub owner: Arc<dyn Fn(&C) -> JobOwner + Send + Sync>,
    /// A command's whole environment.
    pub env: Arc<dyn Fn(&C) -> Env + Send + Sync>,
    pub shell: Shell,
    /// Runs the waits. Reads the times a status tells.
    pub scheduler: Arc<dyn Scheduler>,
    pub caps: ShellCaps,
    /// Called before a command; its answer after.
    pub drift: Option<DriftBegin<C>>,
    /// Posts the reminder of an end no call answered.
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
}

#[derive(Debug, Clone, Copy)]
struct Caps {
    wait_seconds: u64,
    max_wait_seconds: u64,
    write_wait_seconds: u64,
    lines: usize,
}

#[derive(Default)]
struct Waits {
    /// Calls waiting, counted per job id.
    waiting: BTreeMap<String, usize>,
    /// Ended jobs whose end a waiting call is to answer.
    held: BTreeSet<String>,
}

/// One call on a job, until its answer. Dropped unanswered, it ends as a cancel does.
struct Open<'a> {
    waits: &'a Mutex<Waits>,
    jobs: &'a Jobs,
    remind: Option<&'a Remind>,
    id: &'a str,
    /// Its own command: stopped when unanswered.
    stops: bool,
    closed: bool,
}

impl Open<'_> {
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

impl Drop for Open<'_> {
    /// Stops its command. An end held for it goes to a reminder.
    fn drop(&mut self) {
        if self.closed {
            return;
        }
        if self.stops {
            self.jobs.request_stop(self.id);
        }
        let was_held = lock(self.waits).held.remove(self.id);
        if was_held
            && let Some(job) = self.jobs.get(self.id)
            && let Some(remind) = self.remind
        {
            remind(&job, &job_ended(&job));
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

struct Pack<C> {
    ports: ShellPorts<C>,
    caps: Caps,
    descriptors: ShellDescriptors,
    waits: Mutex<Waits>,
    /// The folder's root.
    root: String,
    /// A folder in the root starts with it.
    under: String,
}

////////////////////////////////
//  Constants

pub const SHELL_WAIT_SECONDS: u64 = 30;
pub const SHELL_MAX_WAIT_SECONDS: u64 = 600;
pub const SHELL_WRITE_WAIT_SECONDS: u64 = 2;
pub const SHELL_LINES: u64 = 2000;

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

pub fn too_many_jobs(count: usize) -> ToolFailure {
    failure(
        "tooManyJobs",
        shell_too_many_jobs(&counted(count as u64)),
        SHELL_TOO_MANY_JOBS_FIX,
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

pub fn no_input(job: &str) -> ToolFailure {
    failure("noInput", shell_no_input(job), SHELL_NO_INPUT_FIX)
}

pub fn input_closed(job: &str) -> ToolFailure {
    failure(
        "inputClosed",
        shell_input_closed(job),
        SHELL_INPUT_CLOSED_FIX,
    )
}

/// Listings for `shell`, with the caps' waits and line count.
pub fn shell_descriptors(shell: &str, caps: ShellCaps) -> ShellDescriptors {
    let resolved = Caps::of(caps);
    let wait = counted(resolved.wait_seconds);
    let max_wait = counted(resolved.max_wait_seconds);
    let write_wait = counted(resolved.write_wait_seconds);
    ShellDescriptors {
        run_command: declared(
            "run_command",
            &shell_run_command(shell, &wait, &max_wait, &write_wait),
            listings::run_command::INPUT,
            listings::run_command::OUTPUT,
            RUNS_ALONE,
        ),
        read_job: declared(
            "read_job",
            &shell_read_job(&counted(resolved.lines as u64), &max_wait),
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

/// The reminder of a job's end.
pub fn job_ended(job: &Job) -> Reminder {
    let end = job.end.unwrap_or(JobEnd::Lost);
    let said = match end {
        JobEnd::Exited { code } => {
            shell_end_exited(&code.map_or("?".to_owned(), |code| number_text(f64::from(code))))
        }
        JobEnd::Signaled { signal } => shell_end_signaled(&number_text(f64::from(signal))),
        JobEnd::Stopped => SHELL_END_STOPPED.to_owned(),
        JobEnd::Lost => SHELL_END_LOST.to_owned(),
    };
    let seconds = counted(whole_seconds(
        job.ended_ms.unwrap_or(job.started_ms) - job.started_ms,
    ));
    Reminder {
        key: None,
        act: None,
        next: Some("read_job".to_owned()),
        lines: vec![
            shell_job_ended(&job.id, &said, &seconds, &job.command),
            shell_job_output(&counted(job.lines)),
        ],
    }
}

impl Caps {
    fn of(caps: ShellCaps) -> Self {
        Self {
            wait_seconds: caps.wait_seconds.unwrap_or(SHELL_WAIT_SECONDS),
            max_wait_seconds: caps.max_wait_seconds.unwrap_or(SHELL_MAX_WAIT_SECONDS),
            write_wait_seconds: caps.write_wait_seconds.unwrap_or(SHELL_WRITE_WAIT_SECONDS),
            lines: caps.lines.unwrap_or(SHELL_LINES) as usize,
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
    fn open<'a>(&'a self, id: &'a str, stops: bool) -> Open<'a> {
        Open {
            waits: &self.waits,
            jobs: &self.ports.jobs,
            remind: self.ports.remind.as_ref(),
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

    /// A job's status with the last rows of `picked` that fit.
    fn tail_answer(
        &self,
        id: &str,
        picked: impl Fn(&JobOutput) -> Vec<Row>,
        drift: Drift,
        room: Option<u64>,
    ) -> Ran {
        let (Some(job), Some(output)) = (self.ports.jobs.get(id), self.ports.jobs.output(id))
        else {
            return unknown(id);
        };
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
                shown: shown_lines(shown_span(rows, output.lines + 1)),
                dropped: (output.dropped_lines > 0).then_some(output.dropped_lines),
                changed: drift.changed(),
                status: drift.unread(),
            }
            .encode()
        };
        let rows = fitted_rows(&picked(&output), false, &mut |kept| {
            fits_room(room, &value(kept))
        });
        answered(value(&rows))
    }

    async fn run_command(
        &self,
        input: RunCommandInput,
        call: &Invocation<C>,
    ) -> Result<Ran, Thrown> {
        let place = match self.placed(input.cwd.as_deref()) {
            Ok(folder) => folder,
            Err(error) => return Ok(refused(error)),
        };
        let after = self.began(call).await?;
        let who = self.owner(&call.context);
        let mut args = self.ports.shell.args.clone();
        args.push(input.command.clone());
        let started = self.ports.jobs.start(JobStart {
            who: who.clone(),
            command: input.command.clone(),
            folder: place,
            program: self.ports.shell.program.clone(),
            args,
            env: (self.ports.env)(&call.context),
            stdin: input.interactive.map(|()| Stdin::Pipe),
        });
        let job = match started {
            Ok(job) => job,
            Err(JobRefused::TooMany) => {
                let running = self
                    .ports
                    .jobs
                    .list(&who.owner)
                    .iter()
                    .filter(|job| job.state != JobState::Ended)
                    .count();
                return Ok(refused(too_many_jobs(running)));
            }
            Err(JobRefused::Uncontained) => return Ok(refused(uncontained())),
            Err(_) => return Ok(refused(launch_failed())),
        };
        let id = job.id.clone();
        // A cancelled command does not run on.
        let open = self.open(&id, true);
        let seconds = self.wait_of(
            input.wait,
            if input.interactive.is_some() {
                self.caps.write_wait_seconds
            } else {
                self.caps.wait_seconds
            },
        );
        if seconds > 0 {
            self.waited(&id, Some(seconds), &call.cancel).await;
        }
        let drift = self.drifted(after, &call.cancel).await;
        open.close(&call.cancel)?;
        Ok(self.tail_answer(
            &id,
            |output| {
                picked_rows(
                    &output.text,
                    output.dropped_lines + 1,
                    &LineQuery {
                        limit: self.caps.lines,
                        ..LineQuery::default()
                    },
                )
                .rows
            },
            drift,
            call.room,
        ))
    }

    async fn read_job(&self, input: ReadJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let Some(asked) = self.owned(&input.job, call) else {
            return Ok(unknown(&input.job));
        };
        let finder: Option<LineFinder> = match &input.pattern {
            None => None,
            Some(pattern) => match line_finder(pattern, input.mode.unwrap_or(GrepMode::Text)) {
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
        let (Some(job), Some(output)) = (
            self.ports.jobs.get(&input.job),
            self.ports.jobs.output(&input.job),
        ) else {
            return Ok(unknown(&input.job));
        };
        let status = status_of(&job, self.now_ms(), Some((output.lines, output.bytes)));
        let limit = input.limit.unwrap_or(self.caps.lines as u64) as usize;
        let page = picked_rows(
            &output.text,
            output.dropped_lines + 1,
            &LineQuery {
                offset: input.offset,
                limit,
                find: finder.as_ref(),
            },
        );
        let shown_at = input.offset.unwrap_or(output.lines + 1);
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
                shown: shown_lines(shown_span(rows, shown_at)),
                dropped: (output.dropped_lines > 0).then_some(output.dropped_lines),
                matches: page.matches,
                scan_incomplete: page.scan_incomplete.then_some(()),
            }
            .encode()
        };
        let rows = fitted_rows(&page.rows, input.offset.is_some(), &mut |kept| {
            fits_room(call.room, &value(kept))
        });
        Ok(answered(value(&rows)))
    }

    async fn write_job(&self, input: WriteJobInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let Some(asked) = self.owned(&input.job, call) else {
            return Ok(unknown(&input.job));
        };
        if asked.input.is_none() {
            return Ok(refused(no_input(&input.job)));
        }
        if asked.input != Some(InputState::Open) {
            return Ok(refused(input_closed(&input.job)));
        }
        let Some(before) = self.ports.jobs.output(&input.job) else {
            return Ok(unknown(&input.job));
        };
        let from = next_line(&before);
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
        Ok(self.tail_answer(
            &input.job,
            |output| {
                picked_rows(
                    &output.text,
                    output.dropped_lines + 1,
                    &LineQuery {
                        offset: Some(
                            from.max((output.lines + 1).saturating_sub(self.caps.lines as u64)),
                        ),
                        limit: self.caps.lines,
                        find: None,
                    },
                )
                .rows
            },
            drift,
            call.room,
        ))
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
                    interactive: (job.input == Some(InputState::Open)).then_some(()),
                }
            })
            .collect();
        answered(ListJobsOutput { jobs: listed }.encode())
    }

    /// For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`.
    fn ended(&self, job: &Job) {
        let held = {
            let mut waits = lock(&self.waits);
            let waiting = waits.waiting.get(&job.id).copied().unwrap_or(0);
            if waiting > 0 {
                waits.held.insert(job.id.clone());
            }
            waiting > 0
        };
        if !held && let Some(remind) = &self.ports.remind {
            remind(job, &job_ended(job));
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
        root,
        under,
    });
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
    ];
    crate::tools::declare::pack_tools(pack, rows)
}
