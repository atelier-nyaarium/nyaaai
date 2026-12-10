//! Shell cases.

use std::path::Path;
use std::sync::{Arc, Mutex};

use nyaaai_agentic::files::grep::{LineFinder, line_finder};
use nyaaai_agentic::shell::lines::{
    LineQuery, Row, fitted_rows, numbered_text, picked_rows, shown_span,
};
use nyaaai_agentic::shell::pack::{
    ShellCaps, ShellPack, ShellPorts, input_closed, job_ended as reminder_of, no_input, shell_pack,
    too_many_jobs, uncontained, unknown_job,
};
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::files::GrepMode;
use nyaaai_contract::shapes::tool::ToolOutcome;
use nyaaai_contract::text::text_length;
use nyaaai_contract::time::{Clock, Scheduled, Scheduler, Slept, SteppedClock, SystemScheduler};
use nyaaai_process::env::Env;
use nyaaai_process::folder::{Folder, disk_folder};
use nyaaai_process::jobs::{Job, JobCaps, JobEnd, JobOwner, Jobs, JobsPorts};
use nyaaai_process::shell::{Shell, find_shell, shell_line};
use nyaaai_process::threads::lock;
use nyaaai_testkit::cases::{
    CASE_ID_PREFIX, CASE_NOW_MS, CaseContext, Outcome, TMP_MARK, failed, runtime,
};
use nyaaai_testkit::tree::plant;
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;
use super::tool_host::{PackCall, PackRun, mounted_pack, pack_descriptors};

pub fn line(input: ShellLineInput) -> Outcome<ShellLineResult> {
    Ok(ShellLineResult {
        line: shell_line(&input.program, &input.args, input.cwd.as_deref()),
    })
}

#[cfg(unix)]
fn set_mode(file: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_file: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

/// A planted folder, its `bash` executable or not.
pub fn find(input: ShellFindInput, context: &CaseContext) -> Outcome<ShellFindResult> {
    let tmp = context.tmp()?;
    plant(
        tmp,
        &[TreeEntry {
            path: "bin/bash".to_owned(),
            text: Some(String::new()),
            base64: None,
            link: None,
        }],
    )
    .map_err(failed)?;
    let mode = if input.executable { 0o755 } else { 0o644 };
    set_mode(&tmp.join("bin/bash"), mode).map_err(failed)?;
    let marked = tmp.to_string_lossy();
    let mut env = Env::new();
    env.insert("PATH".to_owned(), input.path.replace(TMP_MARK, &marked));
    let shell = find_shell(&env);
    Ok(ShellFindResult {
        shell: super::shapes::Shell {
            name: shell.name,
            program: shell.program,
            args: shell.args,
        },
    })
}

/// The status clock does not move; waits use real time.
struct CaseScheduler {
    runtime: tokio::runtime::Handle,
}

impl Clock for CaseScheduler {
    fn now_ms(&self) -> i64 {
        CASE_NOW_MS
    }

    fn utc_offset_minutes(&self, _at_ms: i64) -> i64 {
        0
    }
}

impl Scheduler for CaseScheduler {
    fn sleep(&self, ms: i64, cancel: &CancelToken) -> BoxFuture<'static, Slept> {
        SystemScheduler::new(self.runtime.clone()).sleep(ms, cancel)
    }

    fn schedule(&self, ms: i64, run: Box<dyn FnOnce() + Send>) -> Scheduled {
        SystemScheduler::new(self.runtime.clone()).schedule(ms, run)
    }
}

fn case_scheduler() -> Arc<dyn Scheduler> {
    Arc::new(CaseScheduler { runtime: runtime() })
}

fn shell_caps(caps: Option<&super::shapes::ShellCaps>) -> ShellCaps {
    caps.map_or(ShellCaps::default(), |caps| ShellCaps {
        wait_seconds: caps.wait_seconds,
        max_wait_seconds: caps.max_wait_seconds,
        write_wait_seconds: caps.write_wait_seconds,
        lines: caps.lines,
    })
}

fn job_caps(caps: Option<&ShellJobCaps>) -> JobCaps {
    caps.map_or(JobCaps::default(), |caps| JobCaps {
        output_bytes: caps.output_bytes.map(|held| held as usize),
        running: caps.running.map(|held| held as usize),
        ended: caps.ended.map(|held| held as usize),
        grace_ms: caps.grace_ms,
    })
}

fn job_of(job: ShellJob) -> Job {
    Job {
        id: job.id,
        who: JobOwner::default(),
        command: job.command,
        folder: String::new(),
        pid: 0,
        started_ms: job.started_ms,
        marker: String::new(),
        state: nyaaai_process::jobs::JobState::Ended,
        end: Some(match job.end {
            ShellJobEnd::Object1(held) => JobEnd::Exited {
                code: held.code.map(|code| code as i32),
            },
            ShellJobEnd::Object2(held) => JobEnd::Signaled {
                signal: held.signal as i32,
            },
            ShellJobEnd::Object3(_) => JobEnd::Stopped,
            ShellJobEnd::Object4(_) => JobEnd::Lost,
        }),
        ended_ms: Some(job.ended_ms),
        input: None,
        lines: job.lines,
        bytes: 0,
        output_ms: None,
    }
}

fn grep_mode(mode: Option<ShellLineQueryMode>) -> GrepMode {
    match mode {
        Some(ShellLineQueryMode::Regex) => GrepMode::Regex,
        _ => GrepMode::Text,
    }
}

fn line_row(row: Row) -> LineRow {
    LineRow {
        number: row.number as i64,
        text: row.text,
    }
}

/// The pack's listings, as a host shows them.
pub fn descriptors(
    _input: ShellDescriptorsInput,
    context: &CaseContext,
) -> Outcome<ShellDescriptorsResult> {
    let root = context.tmp()?;
    let jobs = Arc::new(Jobs::new(JobsPorts {
        clock: Arc::new(SteppedClock::new(CASE_NOW_MS, 0)),
        ids: Arc::new(nyaaai_contract::id::CountedIds::new(CASE_ID_PREFIX)),
        caps: JobCaps::default(),
        marker_name: None,
        journal: None,
        launch: None,
        ended: None,
    }));
    let pack = shell_pack(ShellPorts {
        root: root.to_string_lossy().into_owned(),
        folder: Arc::new(disk_folder(root).map_err(failed)?),
        jobs: Arc::clone(&jobs),
        owner: Arc::new(|caller: &String| JobOwner {
            owner: caller.clone(),
            ..JobOwner::default()
        }),
        env: Arc::new(|_: &String| Env::new()),
        shell: Shell {
            name: "sh".to_owned(),
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned()],
        },
        scheduler: case_scheduler(),
        caps: ShellCaps::default(),
        drift: None,
        remind: None,
    });
    let described = pack_descriptors("shell", pack.tools);
    jobs.dispose();
    Ok(ShellDescriptorsResult {
        descriptors: described?,
    })
}

/// Every refusal, in its order.
pub fn refusals(input: ShellRefusalsInput) -> Outcome<ShellRefusalsResult> {
    let job = input.job.as_str();
    let items = [
        ("tooManyJobs", too_many_jobs(input.count as usize)),
        ("launchFailed", nyaaai_agentic::shell::pack::launch_failed()),
        ("uncontained", uncontained()),
        ("unknownJob", unknown_job(job)),
        ("noInput", no_input(job)),
        ("inputClosed", input_closed(job)),
    ];
    Ok(ShellRefusalsResult {
        refusals: items
            .into_iter()
            .map(|(name, failure)| ShellRefusalsResultRefusalsItem {
                name: name.to_owned(),
                failure,
            })
            .collect(),
    })
}

/// The reminder each end kind makes.
pub fn job_ended(input: ShellJobEndedInput) -> Outcome<ShellJobEndedResult> {
    Ok(ShellJobEndedResult {
        reminders: input
            .jobs
            .into_iter()
            .map(|job| reminder_of(&job_of(job)))
            .collect(),
    })
}

/// `pickedRows`, then `fittedRows` on the numbered text.
pub fn lines(input: ShellLinesInput) -> Outcome<ShellLinesResult> {
    let all = nyaaai_agentic::files::text::lines_of(&input.text).len() as u64;
    let mut pages = Vec::new();
    for query in &input.queries {
        let finder: Option<LineFinder> = match &query.pattern {
            None => None,
            Some(pattern) => match line_finder(pattern, grep_mode(query.mode)) {
                Ok(finder) => Some(finder),
                Err(_) => return Err("bad pattern".to_owned()),
            },
        };
        let held = picked_rows(
            &input.text,
            input.first,
            &LineQuery {
                offset: query.offset,
                limit: query.limit as usize,
                find: finder.as_ref(),
            },
        );
        let mut fits = |rows: &[Row]| {
            query
                .room
                .is_none_or(|room| text_length(&numbered_text(rows)) as u64 <= room)
        };
        let rows = fitted_rows(&held.rows, query.offset.is_some(), &mut fits);
        let shown = shown_span(&rows, query.offset.unwrap_or(input.first + all));
        pages.push(ShellLinePage {
            rows: rows.into_iter().map(line_row).collect(),
            shown: ShellLinePageShown {
                from: shown.from,
                to: shown.to,
            },
            matches: held.matches,
            scan_incomplete: held.scan_incomplete.then_some(()),
        });
    }
    Ok(ShellLinesResult { pages })
}

/// The pack's listener, set once the pack stands.
type EndedSlot = Arc<Mutex<Option<Arc<dyn Fn(&Job) + Send + Sync>>>>;

/// Calls over one root, with the reminders their ends make.
pub fn pack(input: ShellPackInput, context: &CaseContext) -> Outcome<ShellPackResult> {
    let root = context.tmp()?;
    let reminders: Arc<Mutex<Vec<ShellReminder>>> = Arc::default();
    let slot: EndedSlot = Arc::default();
    let told = Arc::clone(&slot);
    let jobs = Jobs::new(JobsPorts {
        clock: Arc::new(SteppedClock::new(CASE_NOW_MS, 0)),
        ids: Arc::new(nyaaai_contract::id::CountedIds::new(CASE_ID_PREFIX)),
        caps: job_caps(input.job_caps.as_ref()),
        marker_name: None,
        journal: None,
        launch: None,
        ended: Some(Box::new(move |job| {
            let callback = lock(&told).clone();
            if let Some(callback) = callback {
                callback(&job);
            }
        })),
    });
    let jobs = Arc::new(jobs);
    let collected = Arc::clone(&reminders);
    let mut env = Env::new();
    env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
    let folder = Arc::new(disk_folder(root).map_err(failed)?) as Arc<dyn Folder>;
    let ShellPack { tools, ended } = shell_pack(ShellPorts {
        root: root.to_string_lossy().into_owned(),
        folder,
        jobs: Arc::clone(&jobs),
        owner: Arc::new(|caller: &String| JobOwner {
            owner: caller.clone(),
            ..JobOwner::default()
        }),
        env: Arc::new(move |_: &String| env.clone()),
        shell: Shell {
            name: "sh".to_owned(),
            program: "/bin/sh".to_owned(),
            args: vec!["-c".to_owned()],
        },
        scheduler: case_scheduler(),
        caps: shell_caps(input.shell_caps.as_ref()),
        drift: None,
        remind: Some(Arc::new(move |job, reminder| {
            lock(&collected).push(ShellReminder {
                job: job.id.clone(),
                reminder: reminder.clone(),
            });
        })),
    });
    *lock(&slot) = Some(ended);
    let calls = input
        .calls
        .into_iter()
        .map(|call| PackCall {
            tool: call.tool,
            input: call.input,
            caller: call.caller,
            room: call.room,
            plant: call.plant,
            cancel_after_ms: call.cancel_after_ms,
        })
        .collect();
    let answered = mounted_pack(
        PackRun {
            folder: root,
            tree: &input.tree,
            source: "shell",
            settle: Box::new(|_: &ToolOutcome| {}),
            max_input_bytes: None,
            calls,
        },
        || Ok(tools),
    )?;
    jobs.dispose();
    let reminders = std::mem::take(&mut *lock(&reminders));
    Ok(ShellPackResult {
        answers: answered.answers,
        reminders,
        tree: answered.tree,
    })
}
