//! A conversation record as the handoff a CLI session is seeded with.

use std::collections::HashSet;

use nyaaai_contract::handoff::{HANDOFF_MAX_BYTES, capped_handoff};
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryAnswer, HandoffEntryCall, HandoffEntryMessage, HandoffMade,
    HandoffRefusal, HandoffRefused, HandoffSource,
};
use nyaaai_contract::shapes::history::{HistoryPart, HistoryRun};
use nyaaai_contract::shapes::thread::{CallEffect, KnownEntry, RunEnd, Thread, TurnOutcome};

use super::entries::{call_key, known_entries, run_of};
use super::fold::{RunItem, history_of, lasting_text, run_order};

pub const HANDOFF_CLI: &str = "nyaaai";

/// Where the record is read, and the size cap.
#[derive(Debug, Clone, Default)]
pub struct HandoffOptions {
    /// Where the record can be read, when a file holds it.
    pub path: Option<String>,
    /// `HANDOFF_MAX_BYTES` when absent.
    pub max_bytes: Option<usize>,
}

/// A run in sent order: a person's messages, text and calls. No thoughts.
fn run_entries(run: &HistoryRun, elided: &HashSet<String>) -> Vec<HandoffEntry> {
    let mut entries = Vec::new();
    for item in run_order(run) {
        let step = match item {
            RunItem::Messages(part) => {
                let said = part.messages.iter().filter(|held| held.engine.is_none());
                entries.extend(said.map(|message| {
                    HandoffEntry::Message(HandoffEntryMessage {
                        text: lasting_text(message),
                        time: None,
                        origin: None,
                    })
                }));
                continue;
            }
            RunItem::Step(step) => step,
        };
        for part in &step.parts {
            match part {
                HistoryPart::Thought(_) => {}
                HistoryPart::Text(text) => {
                    if !text.text.is_empty() {
                        entries.push(HandoffEntry::Answer(HandoffEntryAnswer {
                            text: text.text.clone(),
                        }));
                    }
                }
                HistoryPart::Call(call) => {
                    let result = if elided.contains(&call_key(&step.id, call.index)) {
                        String::new()
                    } else {
                        call.result.clone()
                    };
                    entries.push(HandoffEntry::Call(HandoffEntryCall {
                        name: call.tool.clone(),
                        input: call.arguments.clone(),
                        result: call.unsettled.is_none().then_some(result),
                        failed: (call.is_error && call.unsettled.is_none()).then_some(()),
                    }));
                }
            }
        }
    }
    entries
}

/// Files its calls wrote, first write first.
fn written_files(runs: &[HistoryRun]) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for step in runs.iter().flat_map(|run| &run.steps) {
        for part in &step.parts {
            let HistoryPart::Call(call) = part else {
                continue;
            };
            let Some(CallEffect::Written(written)) = &call.effect else {
                continue;
            };
            if call.is_error {
                continue;
            }
            for file in &written.files {
                if !files.contains(file) {
                    files.push(file.clone());
                }
            }
        }
    }
    files
}

/// What the fold sends a model, as a handoff: the standing summary, the restored reads, then every shown run.
///
/// Inputs and results are whole; an elided result is empty. Over the cap the oldest go.
/// A parked run's question closes it. A message no run has taken is not in it.
/// Refused when the record holds nothing to hand over.
pub fn handoff_of(thread: &Thread, options: HandoffOptions) -> Result<HandoffMade, HandoffRefused> {
    let history = history_of(thread, false);
    let elided: HashSet<String> = history.covers.elided.iter().cloned().collect();
    let last = history.runs.last().map(|run| run.run_id.as_str());
    let mut entries: Vec<HandoffEntry> = history
        .restored
        .iter()
        .map(|read| {
            HandoffEntry::Call(HandoffEntryCall {
                name: read.tool.clone(),
                input: read.arguments.clone(),
                result: Some(read.text.clone()),
                failed: read.is_error.then_some(()),
            })
        })
        .collect();
    for run in &history.runs {
        entries.extend(run_entries(run, &elided));
    }
    let asked = known_entries(thread)
        .filter_map(|entry| match entry {
            KnownEntry::TurnEnd(end) if Some(end.run_id.as_str()) == last => Some(end),
            _ => None,
        })
        .last();
    let parked = asked.filter(|end| end.outcome == TurnOutcome::Parked);
    if let Some(question) = parked.and_then(|end| end.question.as_ref()) {
        entries.push(HandoffEntry::Answer(HandoffEntryAnswer {
            text: question.clone(),
        }));
    }
    if history.summary.is_none() && entries.is_empty() {
        return Err(HandoffRefused {
            reason: HandoffRefusal::NoConversation,
            detail: "The conversation holds nothing to hand over.".to_owned(),
        });
    }

    let end = last
        .and_then(|id| run_of(thread, id))
        .and_then(|run| run.end);
    let handoff = Handoff {
        from: HandoffSource {
            cli: HANDOFF_CLI.to_owned(),
            session_id: Some(thread.id.clone()),
            version: None,
            path: options.path,
        },
        summary: history.summary.as_ref().map(|summary| summary.text.clone()),
        entries,
        files: written_files(&history.runs),
        left: 0,
        unfinished: last.is_some() && !matches!(end, Some(RunEnd::Done | RunEnd::Parked)),
    };
    Ok(HandoffMade {
        handoff: capped_handoff(handoff, options.max_bytes.unwrap_or(HANDOFF_MAX_BYTES)),
    })
}
