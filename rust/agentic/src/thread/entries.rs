//! Reading a conversation record's entries.

use std::collections::{HashMap, HashSet};

use nyaaai_contract::json::{Record, Value};
use nyaaai_contract::shapes::thread::{
    Coverage, DamagedEntry, Entry, KnownEntry, MessageEntry, StepEntry, StepPart, StoredCall,
    Thread, ThreadRun,
};
use nyaaai_contract::shapes::thread_event::TitleFence;

/// The summary that stands.
#[derive(Debug, Clone, PartialEq)]
pub struct StandingSummary {
    pub id: String,
    pub text: String,
}

/// The compaction state that holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Standing {
    /// The entry that last set it.
    pub head: Option<String>,
    pub summary: Option<StandingSummary>,
    pub covers: Coverage,
    /// Runs a standing cut hides.
    pub cut: HashSet<String>,
}

/// Kinds the fold reads; a damaged one makes it unsafe.
const FOLD_KINDS: [&str; 7] = [
    "message",
    "step",
    "summary",
    "rotation",
    "restoredRead",
    "rewind",
    "cut",
];

pub const NO_COVER: Coverage = Coverage {
    runs: Vec::new(),
    steps: Vec::new(),
    messages: Vec::new(),
    affected_runs: Vec::new(),
    elided: Vec::new(),
};

/// Holds for every entry of a decoded record.
pub fn is_known(entry: &Entry) -> Option<&KnownEntry> {
    match entry {
        Entry::KnownEntry(known) => Some(known),
        Entry::RawEntry(_) => None,
    }
}

/// A record with nothing in it.
pub fn empty_thread(id: String, at: f64, model: Option<String>, effort: Option<String>) -> Thread {
    Thread {
        id,
        title: String::new(),
        titled_by: None,
        model,
        effort,
        created_at: at,
        last_activity: at,
        branched_from: None,
        converted_from: None,
        runs: Vec::new(),
        entries: Vec::new(),
        pruned: None,
        slots: None,
    }
}

pub fn known_entries(thread: &Thread) -> impl Iterator<Item = &KnownEntry> {
    thread.entries.iter().filter_map(is_known)
}

fn text_at<'a>(held: &'a Record<Value>, key: &str) -> Option<&'a str> {
    held.get(key)?.as_str()
}

/// None for a damaged entry.
pub fn known_id(entry: &KnownEntry) -> Option<&str> {
    Some(match entry {
        KnownEntry::Message(held) => &held.id,
        KnownEntry::Step(held) => &held.id,
        KnownEntry::Usage(held) => &held.id,
        KnownEntry::TurnEnd(held) => &held.id,
        KnownEntry::Notice(held) => &held.id,
        KnownEntry::Skipped(held) => &held.id,
        KnownEntry::Summary(held) => &held.id,
        KnownEntry::Rotation(held) => &held.id,
        KnownEntry::RestoredRead(held) => &held.id,
        KnownEntry::Rewind(held) => &held.id,
        KnownEntry::Cut(held) => &held.id,
        KnownEntry::Custom(held) => &held.id,
        KnownEntry::Damaged(_) => return None,
    })
}

/// None for a damaged entry or one stored with no run.
pub fn known_run(entry: &KnownEntry) -> Option<&str> {
    match entry {
        KnownEntry::Message(held) => held.run_id.as_deref(),
        KnownEntry::Step(held) => Some(&held.run_id),
        KnownEntry::Usage(held) => held.run_id.as_deref(),
        KnownEntry::TurnEnd(held) => Some(&held.run_id),
        KnownEntry::Notice(held) => Some(&held.run_id),
        KnownEntry::Skipped(held) => Some(&held.run_id),
        KnownEntry::Summary(held) => held.run_id.as_deref(),
        KnownEntry::Rotation(held) => held.run_id.as_deref(),
        KnownEntry::RestoredRead(held) => held.run_id.as_deref(),
        KnownEntry::Rewind(_) | KnownEntry::Cut(_) => None,
        KnownEntry::Custom(held) => held.run_id.as_deref(),
        KnownEntry::Damaged(_) => None,
    }
}

/// A damaged entry answers the id it was stored with.
pub fn entry_id(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::RawEntry(raw) => text_at(raw, "id"),
        Entry::KnownEntry(KnownEntry::Damaged(damaged)) => text_at(&damaged.value, "id"),
        Entry::KnownEntry(known) => known_id(known),
    }
}

/// A damaged or unknown entry answers the run it was stored with.
pub fn entry_run(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::RawEntry(raw) => text_at(raw, "runId"),
        Entry::KnownEntry(KnownEntry::Damaged(damaged)) => text_at(&damaged.value, "runId"),
        Entry::KnownEntry(known) => known_run(known),
    }
}

pub fn run_of<'a>(thread: &'a Thread, id: &str) -> Option<&'a ThreadRun> {
    thread.runs.iter().find(|run| run.id == id)
}

pub fn call_key(step_id: &str, index: u64) -> String {
    format!("{step_id}/{index}")
}

pub fn step_calls(step: &StepEntry) -> Vec<&StoredCall> {
    step.parts
        .iter()
        .filter_map(|part| match part {
            StepPart::Call(call) => Some(call),
            _ => None,
        })
        .collect()
}

/// Runs of every rewind that stands.
pub fn rewound_runs(thread: &Thread) -> HashSet<&str> {
    let mut rewound = HashSet::new();
    for entry in known_entries(thread) {
        if let KnownEntry::Rewind(rewind) = entry {
            rewound.extend(rewind.runs.iter().map(String::as_str));
        }
    }
    rewound
}

/// The last run, while unsettled.
pub fn working_run(thread: &Thread) -> Option<&ThreadRun> {
    thread.runs.last().filter(|run| run.settled_at.is_none())
}

/// A standing cut hides every run through its boundary and starts the compaction state over. One a standing cut already hides yields to it.
pub fn standing_of(thread: &Thread) -> Standing {
    let rewound = rewound_runs(thread);
    let mut head: Option<&str> = None;
    let mut summary: Option<StandingSummary> = None;
    let none = NO_COVER;
    let mut covers = &none;
    let mut cut: HashSet<String> = HashSet::new();
    for entry in known_entries(thread) {
        if let KnownEntry::Cut(held) = entry {
            let Some(through) = thread.runs.iter().position(|run| run.id == held.through) else {
                continue;
            };
            if rewound.contains(held.through.as_str()) || cut.contains(&held.through) {
                continue;
            }
            head = Some(&held.id);
            covers = &none;
            cut = thread.runs[..=through]
                .iter()
                .map(|run| run.id.clone())
                .collect();
            summary = held.summary.as_ref().map(|own| StandingSummary {
                id: held.id.clone(),
                text: own.text.clone(),
            });
        }
        let (id, after, held_covers) = match entry {
            KnownEntry::Summary(held) => (&held.id, &held.after, &held.covers),
            KnownEntry::Rotation(held) => (&held.id, &held.after, &held.covers),
            _ => continue,
        };
        if after.as_deref() != head {
            continue;
        }
        if held_covers
            .affected_runs
            .iter()
            .any(|run| rewound.contains(run.as_str()))
        {
            continue;
        }
        head = Some(id);
        covers = held_covers;
        if let KnownEntry::Summary(held) = entry {
            summary = Some(StandingSummary {
                id: held.id.clone(),
                text: held.text.clone(),
            });
        }
    }
    Standing {
        head: head.map(str::to_owned),
        summary,
        covers: covers.clone(),
        cut,
    }
}

/// The message, when it starts a run not hidden.
pub fn starts_shown_run<'a>(
    entry: &'a KnownEntry,
    hidden: &HashSet<&str>,
) -> Option<&'a MessageEntry> {
    let KnownEntry::Message(message) = entry else {
        return None;
    };
    let run = message.run_id.as_deref()?;
    let shown = message.starts_run == Some(true) && !hidden.contains(run);
    shown.then_some(message)
}

/// Shown runs from this message on, or None when it starts none.
pub fn rewindable(thread: &Thread, message: &str) -> Option<Vec<String>> {
    let rewound = rewound_runs(thread);
    let from = known_entries(thread).find(|entry| known_id(entry) == Some(message))?;
    let from = starts_shown_run(from, &rewound)?;
    let run = from.run_id.as_deref()?;
    let at = thread.runs.iter().position(|held| held.id == run)?;
    Some(
        thread.runs[at..]
            .iter()
            .filter(|held| !rewound.contains(held.id.as_str()))
            .map(|held| held.id.clone())
            .collect(),
    )
}

/// The latest rewind.
pub fn redoable(thread: &Thread) -> Option<&str> {
    thread
        .entries
        .iter()
        .rev()
        .filter_map(is_known)
        .find_map(|entry| match entry {
            KnownEntry::Rewind(rewind) => Some(rewind.id.as_str()),
            _ => None,
        })
}

/// The run a cut above this row reaches through: the last shown, settled run before the row's own.
pub fn plan_cut(thread: &Thread, row: &str) -> Option<String> {
    let entries = placed_entries(thread);
    let at = entries
        .iter()
        .position(|entry| entry_id(entry) == Some(row))?;
    let own = entry_run(entries[at]);
    let rewound = rewound_runs(thread);
    let Standing { cut, .. } = standing_of(thread);
    let working = working_run(thread).map(|run| run.id.as_str());
    entries[..at]
        .iter()
        .rev()
        .filter_map(|entry| entry_run(entry))
        .find(|run| {
            Some(*run) != own
                && Some(*run) != working
                && !rewound.contains(*run)
                && !cut.contains(*run)
        })
        .map(str::to_owned)
}

/// What a model's title must still find when it lands.
pub fn title_fence(thread: &Thread) -> Option<TitleFence> {
    let rewound = rewound_runs(thread);
    let first = known_entries(thread).find_map(|entry| starts_shown_run(entry, &rewound))?;
    Some(TitleFence {
        first: first.id.clone(),
    })
}

pub fn damaged_entries(thread: &Thread) -> Vec<&DamagedEntry> {
    known_entries(thread)
        .filter_map(|entry| match entry {
            KnownEntry::Damaged(damaged) => Some(damaged),
            _ => None,
        })
        .collect()
}

/// A damaged entry the fold would have read.
pub fn fold_damaged(thread: &Thread) -> bool {
    damaged_entries(thread)
        .iter()
        .any(|damaged| FOLD_KINDS.contains(&text_at(&damaged.value, "kind").unwrap_or("")))
}

/// Display order: a taken message sits right after the step that came before it.
pub fn placed_entries(thread: &Thread) -> Vec<&Entry> {
    let mut moved: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, entry) in thread.entries.iter().enumerate() {
        if let Some(after) = taken_after(entry) {
            moved.entry(after).or_default().push(at);
        }
    }
    if moved.is_empty() {
        return thread.entries.iter().collect();
    }
    let mut step_at: HashMap<&str, usize> = HashMap::new();
    for (at, entry) in thread.entries.iter().enumerate() {
        if let Entry::KnownEntry(KnownEntry::Step(step)) = entry
            && moved.contains_key(step.id.as_str())
        {
            step_at.insert(&step.id, at);
        }
    }
    let later = |at: usize| {
        taken_after(&thread.entries[at])
            .and_then(|after| step_at.get(after))
            .is_some_and(|step| *step > at)
    };
    let mut placed = Vec::new();
    for (at, entry) in thread.entries.iter().enumerate() {
        if later(at) {
            continue;
        }
        placed.push(entry);
        if let Entry::KnownEntry(KnownEntry::Step(step)) = entry {
            let held = moved.get(step.id.as_str()).map_or(&[][..], Vec::as_slice);
            placed.extend(
                held.iter()
                    .filter(|each| later(**each))
                    .map(|each| &thread.entries[*each]),
            );
        }
    }
    placed
}

/// The step a taken message follows.
fn taken_after(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::KnownEntry(KnownEntry::Message(message)) => message.taken.as_ref()?.after.as_deref(),
        _ => None,
    }
}
