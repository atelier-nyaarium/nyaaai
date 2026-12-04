//! Conversation record cases.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;

use nyaaai_agentic::thread::apply::{apply_event, apply_events, replay as replay_events};
use nyaaai_agentic::thread::branch::{BranchInit, branch_of};
use nyaaai_agentic::thread::effects::{resource_key, stale_reads, visible_files_of};
use nyaaai_agentic::thread::entries::{plan_cut as plan_cut_at, working_run};
use nyaaai_agentic::thread::file::{append_thread_file, read_thread_file, write_thread_file};
use nyaaai_agentic::thread::fold::{history_of, read_turns, turns_of};
use nyaaai_agentic::thread::handoff::{HandoffOptions, handoff_of};
use nyaaai_contract::shapes::history::HistoryPart;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_contract::shapes::thread_event::{ThreadEvent, ThreadRefusal};
use nyaaai_testkit::cases::{CaseContext, Outcome, failed};

use super::shapes::*;

/// The empty thread `t1`.
pub(super) fn empty() -> Thread {
    Thread {
        id: "t1".to_owned(),
        title: String::new(),
        titled_by: None,
        model: None,
        effort: None,
        created_at: 0.0,
        last_activity: 0.0,
        branched_from: None,
        converted_from: None,
        runs: Vec::new(),
        entries: Vec::new(),
        pruned: None,
        slots: None,
    }
}

/// Each event in turn; a refused one is listed by its place.
fn applied(
    thread: Option<Thread>,
    events: Vec<ThreadEvent>,
) -> (Thread, Vec<(u64, ThreadRefusal)>) {
    let mut thread = thread.unwrap_or_else(empty);
    let mut refused = Vec::new();
    for (at, event) in events.into_iter().enumerate() {
        if let Err(refusal) = apply_event(&mut thread, event) {
            refused.push((at as u64, refusal));
        }
    }
    (thread, refused)
}

pub fn apply(input: ThreadApplyInput) -> Outcome<ThreadApplyResult> {
    let (thread, refused) = applied(input.thread, input.events);
    let refused = refused
        .into_iter()
        .map(|(at, refusal)| ThreadApplyResultRefusedItem { at, refusal })
        .collect();
    Ok(ThreadApplyResult { thread, refused })
}

/// Every event or none.
pub fn apply_all(input: ThreadApplyAllInput) -> Outcome<ThreadApplyAllResult> {
    let mut thread = input.thread.unwrap_or_else(empty);
    let refusal = apply_events(&mut thread, input.events).err();
    Ok(ThreadApplyAllResult { thread, refusal })
}

/// Stored events as a host reads them back.
pub fn replay(input: ThreadReplayInput) -> Outcome<ThreadReplayResult> {
    let replayed = replay_events(input.thread.unwrap_or_else(empty), &input.events);
    Ok(ThreadReplayResult {
        thread: replayed.thread,
        skipped: replayed.skipped,
    })
}

/// A file's text and what it reads back as. `torn` is a write cut short after `events`.
pub fn file(input: ThreadFileInput, context: &CaseContext) -> Outcome<ThreadFileResult> {
    let path = context.tmp()?.join("thread.jsonl");
    write_thread_file(&path, &empty()).map_err(failed)?;
    for event in &input.events {
        append_thread_file(&path, event).map_err(failed)?;
    }
    OpenOptions::new()
        .append(true)
        .open(&path)
        .and_then(|mut file| file.write_all(input.torn.as_bytes()))
        .map_err(failed)?;
    for event in &input.after {
        append_thread_file(&path, event).map_err(failed)?;
    }
    Ok(ThreadFileResult {
        text: fs::read_to_string(&path).map_err(failed)?,
        read: read_thread_file(&path).map_err(failed)?,
    })
}

/// Where a cut at each row would reach. No `through` refuses it.
pub fn plan_cut(input: ThreadPlanCutInput) -> Outcome<ThreadPlanCutResult> {
    let (thread, _) = applied(input.thread, input.events);
    let plans = input
        .rows
        .into_iter()
        .map(|row| ThreadPlanCutResultPlansItem {
            through: plan_cut_at(&thread, &row),
            row,
        })
        .collect();
    Ok(ThreadPlanCutResult { plans })
}

/// A branch `b1` at time 99 through each row. No `thread` refuses it.
pub fn branch(input: ThreadBranchInput) -> Outcome<ThreadBranchResult> {
    let (thread, _) = applied(input.thread, input.events);
    let init = BranchInit {
        id: "b1",
        now: 99.0,
    };
    let branches = input
        .rows
        .into_iter()
        .map(|row| ThreadBranchResultBranchesItem {
            thread: branch_of(&thread, &row, init),
            row,
        })
        .collect();
    Ok(ThreadBranchResult { branches })
}

/// What the folded history's calls touched: each shown call's target, the stale reads, the files in view.
pub fn effects(input: ThreadEffectsInput) -> Outcome<ThreadEffectsResult> {
    let (thread, _) = applied(input.thread, input.events);
    let history = history_of(&thread);
    let targets = history
        .runs
        .iter()
        .flat_map(|run| &run.steps)
        .flat_map(|step| {
            step.parts.iter().filter_map(move |part| match part {
                HistoryPart::Call(call) => Some(ThreadEffectsResultTargetsItem {
                    call: format!("{}/{}", step.id, call.index),
                    key: resource_key(call.effect.as_ref()),
                }),
                _ => None,
            })
        })
        .collect();
    let current = working_run(&thread).map(|run| run.id.as_str());
    let elided: HashSet<String> = history.covers.elided.iter().cloned().collect();
    Ok(ThreadEffectsResult {
        targets,
        stale: stale_reads(&history.runs, &elided, current),
        visible: visible_files_of(&history.runs, &elided, &history.restored),
    })
}

/// The record the events leave, as the handoff a CLI session is seeded with.
pub fn handoff(input: ThreadHandoffInput) -> Outcome<ThreadHandoffResult> {
    let (thread, _) = applied(input.thread, input.events);
    let options = HandoffOptions {
        path: input.path,
        max_bytes: input.max_bytes.map(|bytes| bytes as usize),
    };
    Ok(match handoff_of(&thread, options) {
        Ok(made) => ThreadHandoffResult {
            handoff: Some(made.handoff),
            refusal: None,
        },
        Err(refused) => ThreadHandoffResult {
            handoff: None,
            refusal: Some(refused.reason),
        },
    })
}

/// The fold of the record the events leave, and the turns a request carries.
pub fn fold(input: ThreadFoldInput) -> Outcome<ThreadFoldResult> {
    let (thread, refused) = applied(input.thread, input.events);
    let history = history_of(&thread);
    let elided: HashSet<String> = history.covers.elided.iter().cloned().collect();
    let reads = read_turns(&history.restored);
    let turns = turns_of(&history.runs, &elided, input.thoughts);
    let refused = refused
        .into_iter()
        .map(|(at, refusal)| ThreadFoldResultRefusedItem { at, refusal })
        .collect();
    Ok(ThreadFoldResult {
        history,
        reads,
        turns,
        refused,
    })
}
