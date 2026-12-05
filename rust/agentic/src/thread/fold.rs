//! What a conversation record sends to a model.

use std::collections::{HashMap, HashSet};

use nyaaai_contract::reminder::{ModelMessageParts, compose_model_message, reminder_blocks};
use nyaaai_contract::shapes::history::{
    History, HistoryCall, HistoryMessages, HistoryMessagesMessagesItem, HistoryPart, HistoryRead,
    HistoryRun, HistoryStep, HistoryStepProducer, HistorySummary,
};
use nyaaai_contract::shapes::reminder::{Reminder, StoredLifetime, StoredReminder};
use nyaaai_contract::shapes::step::{
    Turn, TurnPart, TurnPartCall, TurnPartResult, TurnStep, TurnStepProducer, TurnUser,
};
use nyaaai_contract::shapes::thread::{
    CoveredMessage, CoveredStep, KnownEntry, MessageEntry, StepEntry, StepPart, Thread,
};

use super::entries::{call_key, known_entries, rewound_runs, standing_of, working_run};
use super::kind_rules::rules_of_known;
use crate::prompts::{RESULT_ELIDED, RESULT_UNKNOWN};

/// Where messages sit in their run.
struct Place {
    after: Option<String>,
    last: Option<()>,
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

fn composed<'a>(
    message: &HistoryMessagesMessagesItem,
    reminders: impl Iterator<Item = &'a StoredReminder>,
) -> String {
    let held: Vec<Reminder> = reminders.map(Reminder::from).collect();
    let reminders = reminder_blocks(&held);
    compose_model_message(ModelMessageParts {
        files: message.files.as_deref(),
        reminders: Some(&reminders),
        body: Some(&message.text),
    })
}

/// Composed model text with the message's reminders.
pub fn message_text(message: &HistoryMessagesMessagesItem) -> String {
    composed(message, message.reminders.iter().flatten())
}

pub fn lasting_of(message: &HistoryMessagesMessagesItem) -> impl Iterator<Item = &StoredReminder> {
    message
        .reminders
        .iter()
        .flatten()
        .filter(|reminder| reminder.lifetime == StoredLifetime::Lasting)
}

/// Message text with lasting reminders only.
pub fn lasting_text(message: &HistoryMessagesMessagesItem) -> String {
    composed(message, lasting_of(message))
}

fn history_message(
    entry: &MessageEntry,
    reminders: Vec<StoredReminder>,
) -> HistoryMessagesMessagesItem {
    HistoryMessagesMessagesItem {
        id: entry.id.clone(),
        engine: entry.engine,
        text: entry.text.clone(),
        files: entry.files.clone().filter(|held| !held.is_empty()),
        reminders: Some(reminders).filter(|held| !held.is_empty()),
    }
}

struct PlacedStep<'a> {
    run_id: &'a str,
    id: &'a str,
    at: usize,
}

/// Locates the answering step; untaken messages follow a later run.
fn answered_at(
    entry: &MessageEntry,
    at: usize,
    own: &[&PlacedStep],
    steps: &[PlacedStep],
) -> Option<usize> {
    let after = entry
        .taken
        .as_ref()
        .and_then(|taken| taken.after.as_deref());
    if entry.starts_run == Some(true) || (entry.taken.is_some() && after.is_none()) {
        return own.first().map(|step| step.at);
    }
    let Some(after) = after else {
        let run = entry.run_id.as_deref();
        let later = steps
            .iter()
            .find(|step| Some(step.run_id) != run && step.at > at);
        return later.map(|step| step.at);
    };
    let placed = own.iter().position(|step| step.id == after)?;
    own.get(placed + 1).map(|step| step.at)
}

/// Messages answered before the last `frontSent` shed passing reminders; newer keyed reminders replace older ones.
#[derive(Default)]
struct Shed<'a> {
    sent: HashSet<&'a str>,
    /// Latest sent position for each key.
    newest: HashMap<&'a str, usize>,
    placed: HashMap<&'a str, usize>,
}

impl<'a> Shed<'a> {
    fn of(entries: &[&'a KnownEntry], rewound: &HashSet<&str>, cold_now: bool) -> Self {
        let live = |run: &str| !rewound.contains(run);
        let front = if cold_now {
            Some(entries.len())
        } else {
            entries.iter().rposition(
                |entry| matches!(entry, KnownEntry::FrontSent(sent) if live(&sent.run_id)),
            )
        };
        let mut shed = Self::default();
        let Some(front) = front else {
            return shed;
        };
        let steps: Vec<PlacedStep<'a>> = entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| match entry {
                KnownEntry::Step(step) if live(&step.run_id) => Some(PlacedStep {
                    run_id: &step.run_id,
                    id: &step.id,
                    at,
                }),
                _ => None,
            })
            .collect();
        for (at, entry) in entries.iter().enumerate() {
            let KnownEntry::Message(message) = entry else {
                continue;
            };
            let Some(run_id) = message.run_id.as_deref().filter(|run| live(run)) else {
                continue;
            };
            shed.placed.insert(&message.id, at);
            let own: Vec<&PlacedStep> = steps.iter().filter(|step| step.run_id == run_id).collect();
            if !answered_at(message, at, &own, &steps).is_some_and(|step| step < front) {
                continue;
            }
            shed.sent.insert(&message.id);
            let keys = message.reminders.iter().flatten();
            for key in keys.filter_map(|reminder| reminder.key.as_deref()) {
                shed.newest.insert(key, at);
            }
        }
        shed
    }

    fn reminders_of(&self, message: &MessageEntry) -> Vec<StoredReminder> {
        let sent = self.sent.contains(message.id.as_str());
        let placed = self.placed.get(message.id.as_str()).copied();
        let kept = |reminder: &&StoredReminder| {
            if sent && reminder.lifetime == StoredLifetime::Passing {
                return false;
            }
            let newer = reminder.key.as_deref().and_then(|key| self.newest.get(key));
            newer.is_none_or(|newer| placed.is_some_and(|own| *newer <= own))
        };
        message
            .reminders
            .iter()
            .flatten()
            .filter(kept)
            .cloned()
            .collect()
    }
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
                    unsettled: call.result.is_none().then_some(()),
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
/// `cold_now` treats history as a cold point.
pub fn history_of(thread: &Thread, cold_now: bool) -> History {
    let rewound = rewound_runs(thread);
    let entries: Vec<&KnownEntry> = known_entries(thread).collect();
    let shed = Shed::of(&entries, &rewound, cold_now);
    let standing = standing_of(thread);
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
        if !rules_of_known(entry).sent {
            continue;
        }
        match entry {
            KnownEntry::Message(message) => {
                let Some(run_id) = message.run_id.as_deref() else {
                    continue;
                };
                let Some(place) = place_of(message, working) else {
                    continue;
                };
                if hidden(run_id) || holds(&covered_message, run_id, &message.id) {
                    continue;
                }
                let said = history_message(message, shed.reminders_of(message));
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
            // Sent as the standing summary.
            KnownEntry::Summary(_) => {}
            KnownEntry::Usage(_)
            | KnownEntry::TurnEnd(_)
            | KnownEntry::Notice(_)
            | KnownEntry::Skipped(_)
            | KnownEntry::Rotation(_)
            | KnownEntry::Rewind(_)
            | KnownEntry::FrontSent(_)
            | KnownEntry::Custom(_)
            | KnownEntry::Damaged(_) => unreachable!("no other kind reaches the model"),
        }
    }
    History {
        runs: runs.order,
        summary: standing.summary.as_ref().map(|summary| HistorySummary {
            id: summary.id.clone(),
            text: summary.text.clone(),
        }),
        covers: standing.covers.clone(),
        restored,
        head: standing.head.clone(),
    }
}

fn user_turn(part: &HistoryMessages) -> Turn {
    let texts: Vec<String> = part.messages.iter().map(message_text).collect();
    Turn::User(TurnUser {
        text: texts.join("\n\n"),
    })
}

/// Messages with neither field lead their run.
fn leads(part: &HistoryMessages) -> bool {
    part.after.is_none() && part.last.is_none()
}

/// One item of a run in sent order.
#[derive(Debug, Clone, Copy)]
pub enum RunItem<'a> {
    Messages(&'a HistoryMessages),
    Step(&'a HistoryStep),
}

/// A run in sent order. Messages follow the step that took them. One whose step is gone trails its run.
pub fn run_order(run: &HistoryRun) -> Vec<RunItem<'_>> {
    let steps: HashSet<&str> = run.steps.iter().map(|step| step.id.as_str()).collect();
    let mut order: Vec<RunItem<'_>> = run
        .messages
        .iter()
        .filter(|part| leads(part))
        .map(RunItem::Messages)
        .collect();
    for step in &run.steps {
        order.push(RunItem::Step(step));
        order.extend(
            run.messages
                .iter()
                .filter(|part| part.after.as_deref() == Some(step.id.as_str()))
                .map(RunItem::Messages),
        );
    }
    order.extend(
        run.messages
            .iter()
            .filter(|part| {
                !leads(part)
                    && part
                        .after
                        .as_deref()
                        .is_none_or(|after| !steps.contains(after))
            })
            .map(RunItem::Messages),
    );
    order
}

fn run_turns(run: &HistoryRun, elided: &HashSet<String>) -> Vec<Turn> {
    run_order(run)
        .into_iter()
        .map(|item| match item {
            RunItem::Step(step) => step_turn(step, elided),
            RunItem::Messages(part) => user_turn(part),
        })
        .collect()
}

/// A run a reader took from a CLI session is sent like any other: its calls as calls.
pub fn turns_of(runs: &[HistoryRun], elided: &HashSet<String>) -> Vec<Turn> {
    runs.iter().flat_map(|run| run_turns(run, elided)).collect()
}

/// Each call with its result. `elided` names calls by `call_key`.
pub fn step_turn(step: &HistoryStep, elided: &HashSet<String>) -> Turn {
    let mut parts = Vec::new();
    for part in &step.parts {
        match part {
            HistoryPart::Thought(thought) => {
                if step.thoughts_retired.is_none() {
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
