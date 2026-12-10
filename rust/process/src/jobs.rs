//! Background commands a host owns.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyaaai_contract::id::Ids;
use nyaaai_contract::time::Clock;

use crate::env::Env;
use crate::spawn::{Exit, LaunchSpec, Launched, Signal, Stdin, launch, stop};
use crate::spool::{Sink, Spool, SpoolRead, Stream};
use crate::threads::{Answer, Answered, lock, start};

////////////////////////////////
//  Interfaces & Types

/// Missing caps use defaults.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobCaps {
    /// Output kept per job.
    pub output_bytes: Option<usize>,
    /// Unended jobs per owner.
    pub running: Option<usize>,
    /// Ended jobs kept per owner.
    pub ended: Option<usize>,
    /// `stop`'s grace period.
    pub grace_ms: Option<u64>,
    /// `stopWhere` and `dispose`'s grace period.
    pub shutdown_grace_ms: Option<u64>,
}

/// Whose it is. The manager only compares these.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobOwner {
    pub owner: String,
    pub run: Option<String>,
    pub conversation: Option<String>,
    pub workflow: Option<String>,
}

pub struct JobStart {
    pub who: JobOwner,
    /// As listed.
    pub command: String,
    pub folder: String,
    pub program: String,
    pub args: Vec<String>,
    /// The marker is added last.
    pub env: Env,
    /// Stays open for `write`. Default: no input.
    pub stdin: Option<Stdin>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Running,
    Stopping,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputState {
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobEnd {
    Exited {
        code: Option<i32>,
    },
    Signaled {
        signal: i32,
    },
    /// Asked to.
    Stopped,
    /// Its exit went unseen.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub id: String,
    pub who: JobOwner,
    pub command: String,
    pub folder: String,
    pub pid: u32,
    pub started_ms: i64,
    pub marker: String,
    pub state: JobState,
    pub end: Option<JobEnd>,
    pub ended_ms: Option<i64>,
    /// Of a job started with a pipe.
    pub input: Option<InputState>,
    /// Of output so far, an unfinished last line counted.
    pub lines: u64,
    pub bytes: u64,
    /// When output last came.
    pub output_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobRefused {
    TooMany,
    LaunchFailed(String),
    /// Nothing would end it with the host.
    Uncontained,
    /// Disposed.
    Closed,
    /// The journal could not record it.
    JournalFailed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRead {
    pub read: SpoolRead,
    /// Offset of the first kept byte.
    pub start: u64,
    /// Offset past the last byte.
    pub end: u64,
}

/// A job's kept output, streams merged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobOutput {
    pub text: String,
    /// Whole lines the cap dropped. The text starts in the next.
    pub dropped_lines: u64,
    /// As a `Job` counts them, at this read.
    pub lines: u64,
    pub bytes: u64,
}

/// What a later host kills after a crash. Blocks.
pub trait JobJournal: Send + Sync {
    /// A marker, recorded before the launch.
    fn reserve(&self) -> Result<String, String>;
    fn bind(&self, marker: &str, pid: u32);
    /// Never launched, or its tree is gone.
    fn retire(&self, marker: &str);
}

pub type Launcher = Box<dyn Fn(LaunchSpec) -> Launched + Send + Sync>;

pub struct JobsPorts {
    pub clock: Arc<dyn Clock + Send + Sync>,
    pub ids: Arc<dyn Ids + Send + Sync>,
    pub caps: JobCaps,
    /// Environment name each job carries its marker under.
    pub marker_name: Option<String>,
    pub journal: Option<Arc<dyn JobJournal>>,
    /// Defaults to `launch`.
    pub launch: Option<Launcher>,
    /// Told once per job, on the job's own thread.
    pub ended: Option<Box<dyn Fn(Job) + Send + Sync>>,
}

struct Caps {
    output_bytes: usize,
    running: usize,
    ended: usize,
    grace: Duration,
    shutdown_grace: Duration,
}

struct Held {
    job: Mutex<Job>,
    spool: Arc<Mutex<Spool>>,
    /// When output last came.
    stamp: Arc<Mutex<Option<i64>>>,
    child: Launched,
    /// Set once the end is recorded and told.
    done: Arc<Answer<()>>,
    /// Order of ending.
    ended_at: Mutex<Option<u64>>,
}

/// One start, from its owner's slot to its settle thread. Dropped, it undoes what it still holds: kill, retire, answer, release.
struct Starting<'a> {
    inner: &'a Inner,
    owner: String,
    /// Counted against the cap until listed.
    slot: bool,
    marker: Option<String>,
    held: Option<Arc<Held>>,
}

impl<'a> Starting<'a> {
    /// The owner's slot, or a refusal.
    fn take(inner: &'a Inner, owner: &str) -> Result<Self, JobRefused> {
        let mut state = lock(&inner.state);
        if state.closed {
            return Err(JobRefused::Closed);
        }
        let starting = state.starting.get(owner).copied().unwrap_or(0);
        let unended = inner
            .of(&state, owner)
            .iter()
            .filter(|held| lock(&held.job).state != JobState::Ended)
            .count();
        if unended + starting >= inner.caps.running {
            return Err(JobRefused::TooMany);
        }
        state.starting.insert(owner.to_owned(), starting + 1);
        Ok(Self {
            inner,
            owner: owner.to_owned(),
            slot: true,
            marker: None,
            held: None,
        })
    }

    /// Lists the job and frees its slot in one step, so it never counts twice.
    fn admit(&mut self) -> Result<(), JobRefused> {
        let mut state = lock(&self.inner.state);
        // Disposed while it launched.
        if state.closed {
            return Err(JobRefused::Closed);
        }
        if let Some(held) = &self.held {
            state.held.push(Arc::clone(held));
        }
        release(&mut state, &self.owner);
        self.slot = false;
        Ok(())
    }

    /// Its settle thread owns the end now.
    fn keep(&mut self) {
        self.marker = None;
        self.held = None;
    }
}

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        if let Some(held) = &self.held {
            lock(&self.inner.state)
                .held
                .retain(|kept| !Arc::ptr_eq(kept, held));
            held.child.signal(Signal::Kill);
            held.child.exit().wait();
        }
        if let (Some(journal), Some(marker)) = (&self.inner.ports.journal, &self.marker) {
            journal.retire(marker);
        }
        if let Some(held) = &self.held {
            held.done.set(());
        }
        if self.slot {
            release(&mut lock(&self.inner.state), &self.owner);
        }
    }
}

/// Retires the marker, then answers the waiters, when dropped.
struct Settling<'a> {
    journal: Option<&'a dyn JobJournal>,
    marker: String,
    done: &'a Answer<()>,
}

impl Drop for Settling<'_> {
    fn drop(&mut self) {
        if let Some(journal) = self.journal {
            journal.retire(&self.marker);
        }
        self.done.set(());
    }
}

/// Stamps output as it arrives.
struct StampingSink {
    spool: Arc<Mutex<Spool>>,
    stamp: Arc<Mutex<Option<i64>>>,
    clock: Arc<dyn Clock + Send + Sync>,
}

impl Sink for StampingSink {
    fn push(&self, stream: Stream, bytes: &[u8]) {
        if !bytes.is_empty() {
            *lock(&self.stamp) = Some(self.clock.now_ms());
        }
        lock(&self.spool).push(stream, bytes);
    }

    fn finish(&self, stream: Stream) {
        lock(&self.spool).finish(stream);
    }
}

#[derive(Default)]
struct State {
    /// Start order.
    held: Vec<Arc<Held>>,
    /// Launches under way, per owner.
    starting: BTreeMap<String, usize>,
    ends: u64,
    closed: bool,
}

struct Inner {
    ports: JobsPorts,
    caps: Caps,
    state: Mutex<State>,
}

/// Every job dies with the host: a lifeline, and `dispose`.
pub struct Jobs {
    inner: Arc<Inner>,
}

////////////////////////////////
//  Constants

pub const JOB_OUTPUT_BYTES: usize = 1024 * 1024;
pub const JOB_RUNNING: usize = 8;
pub const JOB_ENDED: usize = 32;
pub const JOB_GRACE_MS: u64 = 30_000;
pub const JOB_SHUTDOWN_GRACE_MS: u64 = 5_000;

////////////////////////////////
//  Functions & Helpers

fn end_of(exit: &Exit) -> JobEnd {
    match exit {
        Exit::Ended {
            signal: Some(signal),
            ..
        } => JobEnd::Signaled { signal: *signal },
        Exit::Ended { code, signal: None } => JobEnd::Exited { code: *code },
        Exit::Failed(_) | Exit::Uncontained => JobEnd::Lost,
    }
}

/// One start of the owner's is over.
fn release(state: &mut State, owner: &str) {
    match state.starting.get(owner).copied().unwrap_or(1) {
        0 | 1 => {
            state.starting.remove(owner);
        }
        left => {
            state.starting.insert(owner.to_owned(), left - 1);
        }
    }
}

fn snapshot(held: &Held) -> Job {
    let mut job = lock(&held.job).clone();
    {
        let spool = lock(&held.spool);
        job.lines = spool.lines();
        job.bytes = spool.end();
    }
    job.output_ms = *lock(&held.stamp);
    job
}

////////////////////////////////
//  Classes

impl Inner {
    fn of(&self, state: &State, owner: &str) -> Vec<Arc<Held>> {
        state
            .held
            .iter()
            .filter(|held| lock(&held.job).who.owner == owner)
            .cloned()
            .collect()
    }

    fn find(&self, id: &str) -> Option<Arc<Held>> {
        lock(&self.state)
            .held
            .iter()
            .find(|held| lock(&held.job).id == id)
            .cloned()
    }

    /// Drops the owner's earliest-ended jobs past the cap.
    fn forget(&self, owner: &str) {
        let mut state = lock(&self.state);
        let mut ended: Vec<(u64, String)> = self
            .of(&state, owner)
            .iter()
            .filter_map(|held| (*lock(&held.ended_at)).map(|at| (at, lock(&held.job).id.clone())))
            .collect();
        ended.sort();
        let over = ended.len().saturating_sub(self.caps.ended);
        let gone: Vec<String> = ended.into_iter().take(over).map(|(_, id)| id).collect();
        state
            .held
            .retain(|held| !gone.contains(&lock(&held.job).id));
    }

    /// Records the end once the child is gone.
    fn settle(self: &Arc<Self>, held: &Arc<Held>) {
        // After the report, and on any way out.
        let _settling = Settling {
            journal: self.ports.journal.as_deref(),
            marker: lock(&held.job).marker.clone(),
            done: &held.done,
        };
        let exit = held.child.exit().wait();
        let told = {
            let mut job = lock(&held.job);
            job.end = Some(if job.state == JobState::Stopping {
                JobEnd::Stopped
            } else {
                end_of(&exit)
            });
            job.state = JobState::Ended;
            if job.input.is_some() {
                job.input = Some(InputState::Closed);
            }
            job.ended_ms = Some(self.ports.clock.now_ms());
            let mut told = job.clone();
            drop(job);
            {
                let spool = lock(&held.spool);
                told.lines = spool.lines();
                told.bytes = spool.end();
            }
            told.output_ms = *lock(&held.stamp);
            told
        };
        {
            let mut state = lock(&self.state);
            *lock(&held.ended_at) = Some(state.ends);
            state.ends += 1;
        }
        self.forget(&told.who.owner);
        if let Some(ended) = &self.ports.ended {
            ended(told);
        }
    }

    /// Starts the stop on its own thread; the end comes through `settle`.
    fn begin_stop(&self, held: &Arc<Held>, grace: Duration) {
        let mut job = lock(&held.job);
        if job.state != JobState::Running {
            return;
        }
        job.state = JobState::Stopping;
        drop(job);
        let stopped = Arc::clone(held);
        if start(move || {
            stop(&stopped.child, grace);
        })
        .is_err()
        {
            // No thread: no grace period.
            held.child.signal(Signal::Kill);
        }
    }
}

impl Jobs {
    pub fn new(ports: JobsPorts) -> Self {
        let caps = Caps {
            output_bytes: ports.caps.output_bytes.unwrap_or(JOB_OUTPUT_BYTES),
            running: ports.caps.running.unwrap_or(JOB_RUNNING),
            ended: ports.caps.ended.unwrap_or(JOB_ENDED),
            grace: Duration::from_millis(ports.caps.grace_ms.unwrap_or(JOB_GRACE_MS)),
            shutdown_grace: Duration::from_millis(
                ports
                    .caps
                    .shutdown_grace_ms
                    .unwrap_or(JOB_SHUTDOWN_GRACE_MS),
            ),
        };
        Self {
            inner: Arc::new(Inner {
                ports,
                caps,
                state: Mutex::new(State::default()),
            }),
        }
    }

    /// Blocks while the journal records it.
    pub fn start(&self, spec: JobStart) -> Result<Job, JobRefused> {
        let mut starting = Starting::take(&self.inner, &spec.who.owner)?;
        let job = self.launched(spec, &mut starting)?;
        starting.keep();
        Ok(job)
    }

    fn launched(&self, spec: JobStart, starting: &mut Starting<'_>) -> Result<Job, JobRefused> {
        let inner = &self.inner;
        let journal = inner.ports.journal.as_ref();
        let id = inner.ports.ids.new_id();
        let marker = match journal {
            Some(journal) => journal.reserve().map_err(|_| JobRefused::JournalFailed)?,
            None => id.clone(),
        };
        starting.marker = Some(marker.clone());
        if lock(&inner.state).closed {
            return Err(JobRefused::Closed);
        }
        let spool = Arc::new(Mutex::new(Spool::new(inner.caps.output_bytes)));
        let stamp = Arc::new(Mutex::new(None));
        let sink: Arc<dyn Sink> = Arc::new(StampingSink {
            spool: Arc::clone(&spool),
            stamp: Arc::clone(&stamp),
            clock: Arc::clone(&inner.ports.clock),
        });
        let mut env = spec.env;
        if let Some(name) = &inner.ports.marker_name {
            env.insert(name.clone(), marker.clone());
        }
        let launch_spec = LaunchSpec {
            program: spec.program,
            args: spec.args,
            cwd: spec.folder.clone(),
            env,
            stdin: spec.stdin.unwrap_or(Stdin::None),
            lifeline: true,
            sink: Some(sink),
        };
        let child = match &inner.ports.launch {
            Some(custom) => custom(launch_spec),
            None => launch(launch_spec),
        };
        let Some(pid) = child.pid() else {
            return Err(match child.exit().wait() {
                Exit::Uncontained => JobRefused::Uncontained,
                Exit::Failed(message) => JobRefused::LaunchFailed(message),
                Exit::Ended { .. } => JobRefused::LaunchFailed(String::new()),
            });
        };
        let job = Job {
            id,
            who: spec.who,
            command: spec.command,
            folder: spec.folder,
            pid,
            started_ms: inner.ports.clock.now_ms(),
            marker,
            state: JobState::Running,
            end: None,
            ended_ms: None,
            input: spec.stdin.map(|_| InputState::Open),
            lines: 0,
            bytes: 0,
            output_ms: None,
        };
        let held = Arc::new(Held {
            job: Mutex::new(job.clone()),
            spool,
            stamp,
            child,
            done: Answer::new(),
            ended_at: Mutex::new(None),
        });
        starting.held = Some(Arc::clone(&held));
        if let Some(journal) = journal {
            journal.bind(&job.marker, pid);
        }
        starting.admit()?;
        let waiter = Arc::clone(inner);
        // Without it nothing would record the end.
        start(move || waiter.settle(&held)).map_err(|_| JobRefused::LaunchFailed(String::new()))?;
        Ok(job)
    }

    pub fn get(&self, id: &str) -> Option<Job> {
        self.inner.find(id).map(|held| snapshot(&held))
    }

    /// Start order.
    pub fn list(&self, owner: &str) -> Vec<Job> {
        let state = lock(&self.inner.state);
        self.inner
            .of(&state, owner)
            .iter()
            .map(|held| snapshot(held))
            .collect()
    }

    pub fn read(&self, id: &str, cursor: u64, max_bytes: usize) -> Option<JobRead> {
        let held = self.inner.find(id)?;
        let spool = lock(&held.spool);
        Some(JobRead {
            read: spool.read(cursor, max_bytes),
            start: spool.start(),
            end: spool.end(),
        })
    }

    /// Its kept output, both streams merged.
    pub fn output(&self, id: &str) -> Option<JobOutput> {
        let held = self.inner.find(id)?;
        let spool = lock(&held.spool);
        Some(JobOutput {
            text: spool.read(spool.start(), usize::MAX).text(),
            dropped_lines: spool.dropped_lines(),
            lines: spool.lines(),
            bytes: spool.end(),
        })
    }

    /// To its stdin. False once its input closed.
    pub fn write(&self, id: &str, text: &str) -> Option<bool> {
        let held = self.inner.find(id)?;
        let mut job = lock(&held.job);
        if job.input != Some(InputState::Open) {
            return Some(false);
        }
        if held.child.write(text.as_bytes()) {
            return Some(true);
        }
        job.input = Some(InputState::Closed);
        Some(false)
    }

    /// Ends its input.
    pub fn close_input(&self, id: &str) {
        let Some(held) = self.inner.find(id) else {
            return;
        };
        let mut job = lock(&held.job);
        if job.input != Some(InputState::Open) {
            return;
        }
        held.child.close_input();
        job.input = Some(InputState::Closed);
    }

    /// Answers once it ended and `ended` was told.
    pub fn wait(&self, id: &str) -> Option<Job> {
        let held = self.inner.find(id)?;
        held.done.wait();
        Some(snapshot(&held))
    }

    /// Answers once it ended and `ended` was told, or at the timeout.
    pub fn wait_for(&self, id: &str, timeout: Duration) -> Option<Job> {
        let held = self.inner.find(id)?;
        held.done.wait_for(timeout);
        Some(snapshot(&held))
    }

    /// Awaited: ready once it ended and `ended` was told.
    pub fn done(&self, id: &str) -> Option<Answered<()>> {
        let held = self.inner.find(id)?;
        Some(Answered(Arc::clone(&held.done)))
    }

    /// Begins a stop and does not wait for the end.
    pub fn request_stop(&self, id: &str) {
        if let Some(held) = self.inner.find(id) {
            self.inner.begin_stop(&held, self.inner.caps.grace);
        }
    }

    /// `Term`, then `Kill` after the grace period. Blocks until it ended.
    pub fn stop(&self, id: &str) -> Option<Job> {
        let held = self.inner.find(id)?;
        self.inner.begin_stop(&held, self.inner.caps.grace);
        held.done.wait();
        Some(snapshot(&held))
    }

    /// Blocks until every match ended.
    pub fn stop_where(&self, matches: impl Fn(&Job) -> bool) -> Vec<Job> {
        let all: Vec<Arc<Held>> = lock(&self.inner.state).held.clone();
        // `matches` runs under no lock.
        let chosen: Vec<Arc<Held>> = all
            .into_iter()
            .filter(|held| {
                let job = snapshot(held);
                job.state != JobState::Ended && matches(&job)
            })
            .collect();
        for held in &chosen {
            self.inner.begin_stop(held, self.inner.caps.shutdown_grace);
        }
        chosen
            .iter()
            .map(|held| {
                held.done.wait();
                snapshot(held)
            })
            .collect()
    }

    /// Stops every job; later starts are refused. Blocks.
    pub fn dispose(&self) {
        lock(&self.inner.state).closed = true;
        self.stop_where(|_| true);
    }
}
