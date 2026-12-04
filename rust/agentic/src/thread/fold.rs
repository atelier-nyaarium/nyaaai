//! What a conversation record sends to a model.

use std::collections::{HashMap, HashSet};

use nyaaai_contract::shapes::history::{
    History, HistoryCall, HistoryMessages, HistoryMessagesMessagesItem, HistoryPart, HistoryRead,
    HistoryRun, HistoryStep, HistoryStepProducer, HistorySummary,
};
use nyaaai_contract::shapes::step::{
    Turn, TurnPart, TurnPartCall, TurnPartResult, TurnStep, TurnStepProducer, TurnUser,
};
use nyaaai_contract::shapes::thread::{
    Coverage, CoveredMessage, CoveredStep, KnownEntry, MessageEntry, StepEntry, StepPart, Thread,
};

use super::entries::{call_key, known_entries, rewound_runs, working_run};
use crate::prompts::{RESULT_ELIDED, RESULT_UNKNOWN, state_note};

struct Standing<'a> {
    head: Option<&'a str>,
    summary: Option<HistorySummary>,
    covers: Coverage,
}

/// Where messages sit in their run.
struct Place {
    after: Option<String>,
    last: Option<()>,
}

/// The summary and coverage that hold, each planned on the one before it.
fn standing_of<'a>(entries: &[&'a KnownEntry], rewound: &HashSet<&str>) -> Standing<'a> {
    let mut standing = Standing {
        head: None,
        summary: None,
        covers: Coverage {
            runs: Vec::new(),
            steps: Vec::new(),
            messages: Vec::new(),
            affected_runs: Vec::new(),
            elided: Vec::new(),
        },
    };
    for entry in entries {
        let (id, after, covers) = match entry {
            KnownEntry::Summary(summary) => (&summary.id, &summary.after, &summary.covers),
            KnownEntry::Rotation(rotation) => (&rotation.id, &rotation.after, &rotation.covers),
            _ => continue,
        };
        if after.as_deref() != standing.head {
            continue;
        }
        if covers
            .affected_runs
            .iter()
            .any(|run| rewound.contains(run.as_str()))
        {
            continue;
        }
        standing.head = Some(id);
        standing.covers = covers.clone();
        if let KnownEntry::Summary(summary) = entry {
            standing.summary = Some(HistorySummary {
                id: summary.id.clone(),
                text: summary.text.clone(),
            });
        }
    }
    standing
}

/// Ids grouped by run.
fn by_run<'a, T>(
    pairs: &'a [T],
    of: impl Fn(&'a T) -> (&'a str, &'a str),
) -> HashMap<&'a str, HashSet<&'a str>> {
    let mut held: HashMap<&str, HashSet<&str>> = HashMap::new();
    for pair in pairs {
        let (run, id) = of(pair);
        held.entry(run).or_default().insert(id);
    }
    held
}

fn holds(held: &HashMap<&str, HashSet<&str>>, run_id: &str, entry: &str) -> bool {
    held.get(run_id).is_some_and(|ids| ids.contains(entry))
}

/// Files, the state note, then the person's text.
fn message_text(entry: &MessageEntry) -> String {
    let mut blocks: Vec<String> = Vec::new();
    if let Some(files) = &entry.files
        && !files.is_empty()
    {
        blocks.push(files.clone());
    }
    if let Some(note) = &entry.note {
        blocks.push(state_note(note));
    }
    blocks.push(entry.text.clone());
    blocks.join("\n\n")
}

/// None leaves the message out.
fn place_of(entry: &MessageEntry, working: Option<&str>) -> Option<Place> {
    if entry.starts_run == Some(true) {
        return Some(Place {
            after: None,
            last: None,
        });
    }
    if let Some(taken) = &entry.taken {
        return Some(Place {
            after: taken.after.clone(),
            last: None,
        });
    }
    if entry.run_id.as_deref() == working {
        return None;
    }
    Some(Place {
        after: None,
        last: Some(()),
    })
}

fn history_step(entry: &StepEntry) -> HistoryStep {
    HistoryStep {
        id: entry.id.clone(),
        producer: HistoryStepProducer {
            model: entry.producer.model.clone(),
            host: entry.producer.host.clone(),
        },
        parts: entry
            .parts
            .iter()
            .map(|part| match part {
                StepPart::Text(text) => HistoryPart::Text(text.clone()),
                StepPart::Thought(thought) => HistoryPart::Thought(thought.clone()),
                StepPart::Call(call) => HistoryPart::Call(HistoryCall {
                    index: call.index,
                    wire_id: call.wire_id.clone().filter(|wire| !wire.is_empty()),
                    tool: call.tool.clone(),
                    arguments: call.arguments.clone(),
                    result: call
                        .result
                        .as_ref()
                        .map_or(RESULT_UNKNOWN, |result| result.text.as_str())
                        .to_owned(),
                    is_error: call.result.as_ref().is_none_or(|result| result.is_error),
                    effect: call.effect.clone(),
                }),
            })
            .collect(),
        thoughts_retired: entry.thoughts_retired,
    }
}

/// Runs in first-shown order.
#[derive(Default)]
struct Runs {
    order: Vec<HistoryRun>,
    at: HashMap<String, usize>,
}

impl Runs {
    fn of(&mut self, run_id: &str) -> &mut HistoryRun {
        let at = match self.at.get(run_id) {
            Some(at) => *at,
            None => {
                self.order.push(HistoryRun {
                    run_id: run_id.to_owned(),
                    messages: Vec::new(),
                    steps: Vec::new(),
                });
                self.at.insert(run_id.to_owned(), self.order.len() - 1);
                self.order.len() - 1
            }
        };
        &mut self.order[at]
    }
}

/// Rewound runs and covered history stay out. A join the working run has not taken waits.
pub fn history_of(thread: &Thread) -> History {
    let rewound = rewound_runs(thread);
    let entries: Vec<&KnownEntry> = known_entries(thread).collect();
    let standing = standing_of(&entries, &rewound);
    let covers = &standing.covers;
    let covered_runs: HashSet<&str> = covers.runs.iter().map(String::as_str).collect();
    let covered_step = by_run(&covers.steps, |step: &CoveredStep| {
        (step.run_id.as_str(), step.step_id.as_str())
    });
    let covered_message = by_run(&covers.messages, |message: &CoveredMessage| {
        (message.run_id.as_str(), message.message_id.as_str())
    });
    let hidden = |run_id: &str| rewound.contains(run_id) || covered_runs.contains(run_id);
    let working = working_run(thread).map(|run| run.id.as_str());
    let summary_id = standing.summary.as_ref().map(|summary| summary.id.as_str());
    let mut runs = Runs::default();
    let mut restored = Vec::new();
    for entry in &entries {
        match entry {
            KnownEntry::Message(message) => {
                let Some(run_id) = message.run_id.as_deref() else {
                    continue;
                };
                if message.withdrawn.is_some() {
                    continue;
                }
                let Some(place) = place_of(message, working) else {
                    continue;
                };
                if hidden(run_id) || holds(&covered_message, run_id, &message.id) {
                    continue;
                }
                let said = HistoryMessagesMessagesItem {
                    id: message.id.clone(),
                    text: message_text(message),
                };
                let messages = &mut runs.of(run_id).messages;
                match messages.last_mut() {
                    Some(last) if last.after == place.after && last.last == place.last => {
                        last.messages.push(said);
                    }
                    _ => messages.push(HistoryMessages {
                        after: place.after,
                        last: place.last,
                        messages: vec![said],
                    }),
                }
            }
            KnownEntry::Step(step) => {
                if hidden(&step.run_id) || holds(&covered_step, &step.run_id, &step.id) {
                    continue;
                }
                runs.of(&step.run_id).steps.push(history_step(step));
            }
            KnownEntry::RestoredRead(read) => {
                if Some(read.summary.as_str()) != summary_id {
                    continue;
                }
                if read
                    .run_id
                    .as_deref()
                    .is_some_and(|run| rewound.contains(run))
                {
                    continue;
                }
                restored.push(HistoryRead {
                    id: read.id.clone(),
                    call_id: read.call_id.clone(),
                    tool: read.tool.clone(),
                    arguments: read.arguments.clone(),
                    text: read.text.clone(),
                    is_error: read.is_error,
                    effect: read.effect.clone(),
                });
            }
            _ => {}
        }
    }
    History {
        runs: runs.order,
        summary: standing.summary.clone(),
        covers: standing.covers.clone(),
        restored,
        head: standing.head.map(str::to_owned),
    }
}

fn user_turn(part: &HistoryMessages) -> Turn {
    let texts: Vec<&str> = part
        .messages
        .iter()
        .map(|message| message.text.as_str())
        .collect();
    Turn::User(TurnUser {
        text: texts.join("\n\n"),
    })
}

/// Messages with neither field lead their run.
fn leads(part: &HistoryMessages) -> bool {
    part.after.is_none() && part.last.is_none()
}

fn run_turns(run: &HistoryRun, elided: &HashSet<String>, thoughts: bool) -> Vec<Turn> {
    let steps: HashSet<&str> = run.steps.iter().map(|step| step.id.as_str()).collect();
    let mut turns: Vec<Turn> = run
        .messages
        .iter()
        .filter(|part| leads(part))
        .map(user_turn)
        .collect();
    for step in &run.steps {
        turns.push(step_turn(step, elided, thoughts));
        turns.extend(
            run.messages
                .iter()
                .filter(|part| part.after.as_deref() == Some(step.id.as_str()))
                .map(user_turn),
        );
    }
    turns.extend(
        run.messages
            .iter()
            .filter(|part| {
                !leads(part)
                    && part
                        .after
                        .as_deref()
                        .is_none_or(|after| !steps.contains(after))
            })
            .map(user_turn),
    );
    turns
}

/// Messages follow the step that took them. One whose step is gone trails its run.
pub fn turns_of(runs: &[HistoryRun], elided: &HashSet<String>, thoughts: bool) -> Vec<Turn> {
    runs.iter()
        .flat_map(|run| run_turns(run, elided, thoughts))
        .collect()
}

/// Each call with its result. `elided` names calls by `call_key`.
pub fn step_turn(step: &HistoryStep, elided: &HashSet<String>, thoughts: bool) -> Turn {
    let sent = thoughts && step.thoughts_retired.is_none();
    let mut parts = Vec::new();
    for part in &step.parts {
        match part {
            HistoryPart::Thought(thought) => {
                if sent {
                    parts.push(TurnPart::Thought(thought.clone()));
                }
            }
            HistoryPart::Text(text) => {
                if !text.text.is_empty() {
                    parts.push(TurnPart::Text(text.clone()));
                }
            }
            HistoryPart::Call(call) => {
                let key = call_key(&step.id, call.index);
                let output = if elided.contains(&key) {
                    RESULT_ELIDED.to_owned()
                } else {
                    call.result.clone()
                };
                parts.push(TurnPart::Call(TurnPartCall {
                    index: call.index as f64,
                    wire_id: call.wire_id.clone().unwrap_or(key),
                    name: call.tool.clone(),
                    arguments: call.arguments.clone(),
                }));
                parts.push(TurnPart::Result(TurnPartResult {
                    index: call.index as f64,
                    output,
                    is_error: call.is_error,
                }));
            }
        }
    }
    Turn::Step(TurnStep {
        producer: Some(TurnStepProducer {
            model: step.producer.model.clone(),
            host: step.producer.host.clone(),
        }),
        parts,
    })
}

pub fn read_turns(reads: &[HistoryRead]) -> Vec<Turn> {
    reads
        .iter()
        .map(|read| {
            Turn::Step(TurnStep {
                producer: None,
                parts: vec![
                    TurnPart::Call(TurnPartCall {
                        index: 0.0,
                        wire_id: read.call_id.clone(),
                        name: read.tool.clone(),
                        arguments: read.arguments.clone(),
                    }),
                    TurnPart::Result(TurnPartResult {
                        index: 0.0,
                        output: read.text.clone(),
                        is_error: read.is_error,
                    }),
                ],
            })
        })
        .collect()
}
