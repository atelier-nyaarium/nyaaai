//! Job manager cases: background commands a host application owns.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use nyaaai_contract::id::{CountedIds, Ids};
use nyaaai_contract::time::{Clock, SteppedClock};
use nyaaai_process::env::Env;
use nyaaai_process::jobs::{
    InputState, Job, JobCaps, JobEnd, JobJournal, JobOwner, JobRead, JobRefused, JobStart,
    JobState, Jobs, JobsPorts,
};
use nyaaai_process::spawn::Stdin;
use nyaaai_process::spool::Stream;
use nyaaai_process::threads::lock;
use nyaaai_testkit::cases::{CASE_ID_PREFIX, CASE_NOW_MS, CaseContext, Outcome};

use super::shapes::*;

/// Given for a job to end.
const WAIT: Duration = Duration::from_secs(20);

/// Its calls, as lines.
struct CaseJournal {
    fails: bool,
    marks: Mutex<usize>,
    lines: Mutex<Vec<String>>,
}

impl CaseJournal {
    fn note(&self, line: String) {
        lock(&self.lines).push(line);
    }

    fn lines(&self) -> Vec<String> {
        lock(&self.lines).clone()
    }
}

impl JobJournal for CaseJournal {
    fn reserve(&self) -> Result<String, String> {
        if self.fails {
            self.note("reserve failed".to_owned());
            return Err("the journal refuses".to_owned());
        }
        let marker = {
            let mut marks = lock(&self.marks);
            *marks += 1;
            format!("m{marks}")
        };
        self.note(format!("reserve {marker}"));
        Ok(marker)
    }

    fn bind(&self, marker: &str, _pid: u32) {
        self.note(format!("bind {marker}"));
    }

    fn retire(&self, marker: &str) {
        self.note(format!("retire {marker}"));
    }
}

/// Each job's id and end, in the order told.
#[derive(Default)]
struct Ends {
    held: Mutex<Vec<(String, JobEnd)>>,
    told: Condvar,
}

fn wait_ended(ends: &Ends, id: &str) -> Outcome<()> {
    let started = Instant::now();
    let mut held = lock(&ends.held);
    while !held.iter().any(|(held_id, _)| held_id == id) {
        let left = WAIT.saturating_sub(started.elapsed());
        if left.is_zero() {
            return Err("the job did not end".to_owned());
        }
        let (next, _) = ends
            .told
            .wait_timeout(held, left)
            .unwrap_or_else(|poison| poison.into_inner());
        held = next;
    }
    Ok(())
}

fn stream_view(stream: Stream) -> JobReadViewPartsItemStream {
    match stream {
        Stream::Out => JobReadViewPartsItemStream::Out,
        Stream::Err => JobReadViewPartsItemStream::Err,
    }
}

fn state_view(state: JobState) -> JobViewState {
    match state {
        JobState::Running => JobViewState::Running,
        JobState::Stopping => JobViewState::Stopping,
        JobState::Ended => JobViewState::Ended,
    }
}

fn input_view(input: InputState) -> JobViewInput {
    match input {
        InputState::Open => JobViewInput::Open,
        InputState::Closed => JobViewInput::Closed,
    }
}

fn end_view(end: JobEnd) -> JobEndView {
    match end {
        JobEnd::Exited { code } => JobEndView::Object1(JobEndViewObject1 {
            code: code.map(i64::from),
        }),
        JobEnd::Signaled { signal } => JobEndView::Object2(JobEndViewObject2 {
            signal: i64::from(signal),
        }),
        JobEnd::Stopped => JobEndView::Object3(JobEndViewObject3 {}),
        JobEnd::Lost => JobEndView::Object4(JobEndViewObject4 {}),
    }
}

fn view(job: &Job) -> JobView {
    JobView {
        id: job.id.clone(),
        owner: job.who.owner.clone(),
        command: job.command.clone(),
        folder: job.folder.clone(),
        marker: job.marker.clone(),
        state: state_view(job.state),
        end: job.end.map(end_view),
        started_ms: job.started_ms,
        ended_ms: job.ended_ms,
        lines: job.lines,
        bytes: job.bytes,
        input: job.input.map(input_view),
        output_stamped: job.output_ms.is_some(),
    }
}

fn read_view(read: &JobRead) -> JobReadView {
    JobReadView {
        parts: read
            .read
            .parts
            .iter()
            .map(|part| JobReadViewPartsItem {
                stream: stream_view(part.stream),
                text: part.text.clone(),
            })
            .collect(),
        next: read.read.next,
        dropped: read.read.dropped,
        start: read.start,
        end: read.end,
    }
}

fn refusal_view(refused: JobRefused) -> JobRefusal {
    match refused {
        JobRefused::LaunchFailed(_) => JobRefusal::LaunchFailed,
        JobRefused::Uncontained => JobRefusal::Uncontained,
        JobRefused::Closed => JobRefusal::Closed,
        JobRefused::JournalFailed => JobRefusal::JournalFailed,
    }
}

pub fn run(input: JobsRunInput, context: &CaseContext) -> Outcome<JobsRunResult> {
    let journal = Arc::new(CaseJournal {
        fails: input.journal_fails.unwrap_or(false),
        marks: Mutex::new(0),
        lines: Mutex::new(Vec::new()),
    });
    let ends = Arc::new(Ends::default());
    let told = Arc::clone(&ends);
    let ended: Box<dyn Fn(Job) + Send + Sync> = Box::new(move |job| {
        if let Some(end) = job.end {
            lock(&told.held).push((job.id.clone(), end));
        }
        told.told.notify_all();
    });
    let caps = input
        .caps
        .as_ref()
        .map(|caps| JobCaps {
            output_bytes: caps.output_bytes.map(|held| held as usize),
            ended: caps.ended.map(|held| held as usize),
            grace_ms: caps.grace_ms,
            shutdown_grace_ms: caps.shutdown_grace_ms,
        })
        .unwrap_or_default();
    let mut env = Env::new();
    env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
    let folder = context.tmp()?.to_string_lossy().into_owned();
    let jobs = Jobs::new(JobsPorts {
        clock: Arc::new(SteppedClock::new(CASE_NOW_MS, 0)) as Arc<dyn Clock + Send + Sync>,
        ids: Arc::new(CountedIds::new(CASE_ID_PREFIX)) as Arc<dyn Ids + Send + Sync>,
        caps,
        marker_name: Some("CASE_MARKER".to_owned()),
        journal: Some(journal.clone()),
        launch: None,
        ended: Some(ended),
    });
    let mut steps = Vec::new();
    for step in input.steps {
        match step {
            JobStep::Object1(held) => {
                let command = held.start.command;
                let started = jobs.start(
                    JobStart {
                        who: JobOwner {
                            owner: held.start.owner,
                            ..JobOwner::default()
                        },
                        command: command.clone(),
                        folder: folder.clone(),
                        program: "/bin/sh".to_owned(),
                        args: vec!["-c".to_owned(), command],
                        env: env.clone(),
                        stdin: held.start.stdin.map(|()| Stdin::Pipe),
                    },
                    |_| {},
                );
                let answer = match started {
                    Ok(job) => JobOutcomeObject1Started::JobView(view(&job)),
                    Err(refused) => {
                        JobOutcomeObject1Started::Object(JobOutcomeObject1StartedObject {
                            refused: refusal_view(refused),
                        })
                    }
                };
                steps.push(JobOutcome::Object1(JobOutcomeObject1 { started: answer }));
            }
            JobStep::Object2(held) => {
                wait_ended(&ends, &held.wait)?;
                steps.push(JobOutcome::Object2(JobOutcomeObject2 { waited: held.wait }));
            }
            JobStep::Object3(held) => {
                let read = jobs.read(&held.read, held.cursor, held.max as usize);
                let answer = match read {
                    Some(read) => JobOutcomeObject3Read::JobReadView(read_view(&read)),
                    None => JobOutcomeObject3Read::Unknown,
                };
                steps.push(JobOutcome::Object3(JobOutcomeObject3 { read: answer }));
            }
            JobStep::Object4(held) => {
                let output = jobs.output(&held.output);
                let answer = match output {
                    Some(output) => {
                        JobOutcomeObject4Output::Object(JobOutcomeObject4OutputObject {
                            text: output.text,
                            dropped_lines: output.dropped_lines,
                            lines: output.lines,
                            bytes: output.bytes,
                        })
                    }
                    None => JobOutcomeObject4Output::Unknown,
                };
                steps.push(JobOutcome::Object4(JobOutcomeObject4 { output: answer }));
            }
            JobStep::Object5(held) => {
                let written = jobs.write(&held.write, &held.text);
                let answer = match written {
                    Some(written) => JobOutcomeObject5Written::Flag(written),
                    None => JobOutcomeObject5Written::Unknown,
                };
                steps.push(JobOutcome::Object5(JobOutcomeObject5 { written: answer }));
            }
            JobStep::Object6(held) => {
                jobs.close_input(&held.close_input);
                steps.push(JobOutcome::Object6(JobOutcomeObject6 {
                    closed_input: JobOutcomeObject6ClosedInput::Text(held.close_input),
                }));
            }
            JobStep::Object7(held) => {
                let answer = match jobs.stop(&held.stop) {
                    Some(job) => JobOutcomeObject7Stopped::JobView(view(&job)),
                    None => JobOutcomeObject7Stopped::Unknown,
                };
                steps.push(JobOutcome::Object7(JobOutcomeObject7 { stopped: answer }));
            }
            JobStep::Object8(held) => {
                let owner = held.stop_where;
                let stopped = jobs.stop_where(|job| job.who.owner == owner);
                steps.push(JobOutcome::Object8(JobOutcomeObject8 {
                    stop_where: stopped.iter().map(view).collect(),
                }));
            }
            JobStep::Object9(held) => {
                let list = jobs.list(&held.list);
                steps.push(JobOutcome::Object9(JobOutcomeObject9 {
                    list: list.iter().map(view).collect(),
                }));
            }
            JobStep::Object10(held) => {
                let answer = match jobs.get(&held.get) {
                    Some(job) => JobOutcomeObject10Get::JobView(view(&job)),
                    None => JobOutcomeObject10Get::Unknown,
                };
                steps.push(JobOutcome::Object10(JobOutcomeObject10 { get: answer }));
            }
            JobStep::Object11(_) => {
                jobs.dispose();
                steps.push(JobOutcome::Object11(JobOutcomeObject11 {}));
            }
        }
    }
    jobs.dispose();
    let ended = lock(&ends.held)
        .iter()
        .map(|(id, end)| JobsRunResultEndedItem {
            id: id.clone(),
            end: end_view(*end),
        })
        .collect();
    Ok(JobsRunResult {
        steps,
        journal: journal.lines(),
        ended,
    })
}
