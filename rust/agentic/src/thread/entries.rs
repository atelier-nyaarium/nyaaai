//! Reading a conversation record's entries.

use std::collections::{HashMap, HashSet};

use nyaaai_contract::json::{Record, Value};
use nyaaai_contract::shapes::thread::{
    Coverage, DamagedEntry, Entry, KnownEntry, MessageEntry, StepEntry, StepPart, StoredCall,
    SummaryEntry, Thread, ThreadRun,
};
use nyaaai_contract::shapes::thread_event::TitleFence;

use super::kind_rules::{KINDS, KindRules, RAW_RULES, ShownRule, rules_of_known};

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
}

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

/// Raw and damaged entries answer `RAW_RULES`.
pub fn rules_of(entry: &Entry) -> KindRules {
    is_known(entry).map_or(RAW_RULES, rules_of_known)
}

/// What a stored kind answers; one this build does not know answers `RAW_RULES`.
pub fn stored_rules(kind: Option<&str>) -> KindRules {
    KINDS
        .iter()
        .find(|(known, _)| kind == Some(*known))
        .map_or(RAW_RULES, |(_, rules)| *rules)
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
        KnownEntry::FrontSent(held) => &held.id,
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
        KnownEntry::Rewind(_) => None,
        KnownEntry::FrontSent(held) => Some(&held.run_id),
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

pub fn standing_of(thread: &Thread) -> Standing {
    let rewound = rewound_runs(thread);
    let mut head: Option<&str> = None;
    let mut summary: Option<StandingSummary> = None;
    let none = NO_COVER;
    let mut covers = &none;
    for entry in known_entries(thread) {
        let (id, after, held_covers) = match entry {
            KnownEntry::Summary(held) => (&held.id, &held.after, &held.covers),
            KnownEntry::Rotation(held) => (&held.id, &held.after, &held.covers),
            _ => continue,
        };
        if after.is_some() && after.as_deref() != head {
            continue;
        }
        if covers_any(held_covers, &rewound) {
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

/// Runs a compaction above this row covers: through the last shown, settled run before the row's own. None when a summary covers them already.
pub fn runs_above(thread: &Thread, row: &str) -> Option<Vec<String>> {
    let entries = placed_entries(thread);
    let at = entries
        .iter()
        .position(|entry| entry_id(entry) == Some(row))?;
    let own = entry_run(entries[at]);
    let working = working_run(thread).map(|run| run.id.as_str());
    let rewound = rewound_runs(thread);
    let above: HashSet<&str> = entries[..at]
        .iter()
        .filter_map(|entry| entry_run(entry))
        .collect();
    let reach = thread.runs.iter().rposition(|run| {
        let id = run.id.as_str();
        above.contains(id) && Some(id) != own && Some(id) != working && !rewound.contains(id)
    })?;
    if standing_of(thread)
        .covers
        .runs
        .contains(&thread.runs[reach].id)
    {
        return None;
    }
    Some(
        thread.runs[..=reach]
            .iter()
            .filter(|run| !rewound.contains(run.id.as_str()))
            .map(|run| run.id.clone())
            .collect(),
    )
}

/// The summary made between runs since the last message, or None.
pub fn uncompactable(thread: &Thread) -> Option<&str> {
    let last = thread
        .entries
        .iter()
        .rev()
        .filter_map(is_known)
        .find(|entry| {
            matches!(
                entry,
                KnownEntry::Message(_) | KnownEntry::Summary(_) | KnownEntry::Rotation(_)
            )
        })?;
    match last {
        KnownEntry::Summary(held) if held.run_id.is_none() && !held.covers.runs.is_empty() => {
            Some(&held.id)
        }
        _ => None,
    }
}

/// The summary, when it covers runs to delete.
pub fn clearable<'a>(thread: &'a Thread, summary: &str) -> Option<&'a SummaryEntry> {
    let held = known_entries(thread).find_map(|entry| match entry {
        KnownEntry::Summary(held) if held.id == summary => Some(held),
        _ => None,
    })?;
    let rewound = rewound_runs(thread);
    (!held.covers.runs.is_empty() && !covers_any(&held.covers, &rewound)).then_some(held)
}

fn covers_any(covers: &Coverage, runs: &HashSet<&str>) -> bool {
    covers
        .affected_runs
        .iter()
        .any(|run| runs.contains(run.as_str()))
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

/// A damaged entry whose kind blocks a new run.
pub fn fold_damaged(thread: &Thread) -> bool {
    damaged_entries(thread)
        .iter()
        .any(|damaged| stored_rules(text_at(&damaged.value, "kind")).blocks_run)
}

/// Sent order: a taken message sits right after the step that came before it.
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

/// Display order: as sent, and each summary below the last run it covers whole. Rewound runs and the summaries they void are left out.
pub fn shown_entries(thread: &Thread) -> Vec<&Entry> {
    let rewound = rewound_runs(thread);
    let mut below: HashMap<&str, Vec<&Entry>> = HashMap::new();
    let mut rest = placed_entries(thread);
    rest.retain(|entry| {
        if entry_run(entry).is_some_and(|run| rewound.contains(run)) {
            return false;
        }
        match rules_of(entry).shown {
            ShownRule::Hidden => return false,
            ShownRule::Row => return true,
            ShownRule::Special => {}
        }
        let Some(KnownEntry::Summary(held)) = is_known(entry) else {
            unreachable!("only a summary is placed by code");
        };
        if covers_any(&held.covers, &rewound) {
            return false;
        }
        let covered = |run: &&ThreadRun| held.covers.runs.contains(&run.id);
        let Some(last) = thread.runs.iter().rfind(covered) else {
            return true;
        };
        below.entry(&last.id).or_default().push(entry);
        false
    });
    let mut ends: HashMap<&str, usize> = HashMap::new();
    for (at, entry) in rest.iter().enumerate() {
        if !rules_of(entry).trails
            && let Some(run) = entry_run(entry)
        {
            ends.insert(run, at);
        }
    }
    let mut shown = Vec::new();
    for (at, entry) in rest.into_iter().enumerate() {
        shown.push(entry);
        if let Some(run) = entry_run(entry)
            && ends.get(run) == Some(&at)
        {
            shown.extend(below.remove(run).unwrap_or_default());
        }
    }
    shown
}

/// The step a taken message follows.
fn taken_after(entry: &Entry) -> Option<&str> {
    match entry {
        Entry::KnownEntry(KnownEntry::Message(message)) => message.taken.as_ref()?.after.as_deref(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use nyaaai_contract::shapes::thread::KnownEntry;

    use super::KINDS;

    #[test]
    fn every_known_kind_has_rules() {
        assert_eq!(KINDS.map(|(kind, _)| kind).as_slice(), KnownEntry::TAGS);
    }
}
