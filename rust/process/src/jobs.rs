//! Background commands a host owns.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyaaai_contract::id::Ids;
use nyaaai_contract::time::Clock;

use crate::env::Env;
use crate::spawn::{Exit, LaunchSpec, Launched, Signal, Stdin, launch, stop};
use crate::spool::{Spool, SpoolRead};
use crate::threads::{Answer, lock, start};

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
    pub grace_ms: Option<u64>,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Running,
    Stopping,
    Ended,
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
}

struct Held {
    job: Mutex<Job>,
    spool: Arc<Mutex<Spool>>,
    child: Launched,
    /// Set once the end is recorded.
    done: Arc<Answer<()>>,
    /// Order of ending.
    ended_at: Mutex<Option<u64>>,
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
pub const JOB_GRACE_MS: u64 = 5_000;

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

fn snapshot(held: &Held) -> Job {
    lock(&held.job).clone()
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
        let exit = held.child.exit().wait();
        let job = {
            let mut job = lock(&held.job);
            job.end = Some(if job.state == JobState::Stopping {
                JobEnd::Stopped
            } else {
                end_of(&exit)
            });
            job.state = JobState::Ended;
            job.ended_ms = Some(self.ports.clock.now_ms());
            job.clone()
        };
        {
            let mut state = lock(&self.state);
            *lock(&held.ended_at) = Some(state.ends);
            state.ends += 1;
        }
        if let Some(journal) = &self.ports.journal {
            journal.retire(&job.marker);
        }
        self.forget(&job.who.owner);
        if let Some(ended) = &self.ports.ended {
            ended(job);
        }
        held.done.set(());
    }

    /// Starts the stop on its own thread; the end comes through `settle`.
    fn begin_stop(&self, held: &Arc<Held>) {
        let mut job = lock(&held.job);
        if job.state != JobState::Running {
            return;
        }
        job.state = JobState::Stopping;
        drop(job);
        let (stopped, grace) = (Arc::clone(held), self.caps.grace);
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
        let inner = &self.inner;
        let owner = spec.who.owner.clone();
        {
            let mut state = lock(&inner.state);
            if state.closed {
                return Err(JobRefused::Closed);
            }
            let starting = state.starting.get(&owner).copied().unwrap_or(0);
            let unended = inner
                .of(&state, &owner)
                .iter()
                .filter(|held| lock(&held.job).state != JobState::Ended)
                .count();
            if unended + starting >= inner.caps.running {
                return Err(JobRefused::TooMany);
            }
            state.starting.insert(owner.clone(), starting + 1);
        }
        let started = self.launched(spec);
        let mut state = lock(&inner.state);
        match state.starting.get(&owner).copied().unwrap_or(1) {
            0 | 1 => state.starting.remove(&owner),
            left => state.starting.insert(owner, left - 1),
        };
        started
    }

    fn launched(&self, spec: JobStart) -> Result<Job, JobRefused> {
        let inner = &self.inner;
        let journal = inner.ports.journal.as_ref();
        let marker = match journal {
            Some(journal) => journal.reserve().map_err(|_| JobRefused::JournalFailed)?,
            None => inner.ports.ids.new_id(),
        };
        let retired = |refused: JobRefused| {
            if let Some(journal) = journal {
                journal.retire(&marker);
            }
            Err(refused)
        };
        if lock(&inner.state).closed {
            return retired(JobRefused::Closed);
        }
        let spool = Arc::new(Mutex::new(Spool::new(inner.caps.output_bytes)));
        let mut env = spec.env;
        if let Some(name) = &inner.ports.marker_name {
            env.insert(name.clone(), marker.clone());
        }
        let launch_spec = LaunchSpec {
            program: spec.program,
            args: spec.args,
            cwd: spec.folder.clone(),
            env,
            stdin: Stdin::None,
            lifeline: true,
            sink: Some(spool.clone()),
        };
        let child = match &inner.ports.launch {
            Some(custom) => custom(launch_spec),
            None => launch(launch_spec),
        };
        let Some(pid) = child.pid() else {
            return retired(match child.exit().wait() {
                Exit::Uncontained => JobRefused::Uncontained,
                Exit::Failed(message) => JobRefused::LaunchFailed(message),
                Exit::Ended { .. } => JobRefused::LaunchFailed(String::new()),
            });
        };
        if let Some(journal) = journal {
            journal.bind(&marker, pid);
        }
        let job = Job {
            id: inner.ports.ids.new_id(),
            who: spec.who,
            command: spec.command,
            folder: spec.folder,
            pid,
            started_ms: inner.ports.clock.now_ms(),
            marker,
            state: JobState::Running,
            end: None,
            ended_ms: None,
        };
        let held = Arc::new(Held {
            job: Mutex::new(job.clone()),
            spool,
            child,
            done: Answer::new(),
            ended_at: Mutex::new(None),
        });
        lock(&inner.state).held.push(Arc::clone(&held));
        let (waiter, waited) = (Arc::clone(inner), Arc::clone(&held));
        if start(move || waiter.settle(&waited)).is_err() {
            // Nothing would record its end.
            inner.begin_stop(&held);
            inner.settle(&held);
            return Err(JobRefused::LaunchFailed(String::new()));
        }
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

    /// `Term`, then `Kill` after the grace period. Blocks until it ended.
    pub fn stop(&self, id: &str) -> Option<Job> {
        let held = self.inner.find(id)?;
        self.inner.begin_stop(&held);
        held.done.wait();
        Some(snapshot(&held))
    }

    /// Blocks until every match ended.
    pub fn stop_where(&self, matches: impl Fn(&Job) -> bool) -> Vec<Job> {
        let chosen: Vec<Arc<Held>> = lock(&self.inner.state)
            .held
            .iter()
            .filter(|held| {
                let job = lock(&held.job);
                job.state != JobState::Ended && matches(&job)
            })
            .cloned()
            .collect();
        for held in &chosen {
            self.inner.begin_stop(held);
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
