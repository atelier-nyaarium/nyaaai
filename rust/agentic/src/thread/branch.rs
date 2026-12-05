//! A new conversation from part of another.

use std::collections::HashSet;

use nyaaai_contract::shapes::thread::{
    Entry, KnownEntry, Thread, ThreadBranchedFrom, UsageEntryPurpose,
};

use super::entries::{
    entry_id, entry_run, is_known, placed_entries, rewound_runs, rules_of, working_run,
};
use super::kind_rules::BranchRule;
use super::prune::{end_undo, without_runs};

#[derive(Debug, Clone, Copy)]
pub struct BranchInit<'a> {
    pub id: &'a str,
    pub now: f64,
}

/// Spend stays with the thread that paid it.
fn unpaid(entry: Entry) -> Entry {
    match entry {
        Entry::KnownEntry(KnownEntry::Summary(mut summary)) if summary.run_id.is_none() => {
            summary.tokens = None;
            summary.cost = None;
            Entry::KnownEntry(KnownEntry::Summary(summary))
        }
        other => other,
    }
}

/// The rows shown at or above `through`, as a thread of their own. None when no row has that id.
/// Rewound runs and the working run stay behind. So does a summary made between runs that covers the row's own.
pub fn branch_of(source: &Thread, through: &str, init: BranchInit) -> Option<Thread> {
    let placed = placed_entries(source);
    let at = placed
        .iter()
        .position(|entry| entry_id(entry) == Some(through))?;
    let above: HashSet<*const Entry> = placed[..=at]
        .iter()
        .map(|entry| *entry as *const Entry)
        .collect();
    let is_above = |entry: &Entry| above.contains(&(entry as *const Entry));
    let mut dead: HashSet<String> = rewound_runs(source)
        .into_iter()
        .map(str::to_owned)
        .collect();
    if let Some(working) = working_run(source) {
        dead.insert(working.id.clone());
    }
    let run_at = |id: &str| source.runs.iter().position(|run| run.id == id);
    let mut reach: Option<usize> = None;
    for entry in &placed[..=at] {
        if let Some(run) = entry_run(entry)
            && !dead.contains(run)
            && let Some(place) = run_at(run)
        {
            reach = Some(reach.map_or(place, |held| held.max(place)));
        }
    }
    let mut summaries: HashSet<&str> = HashSet::new();
    let mut entries = Vec::new();
    for entry in &source.entries {
        let keep = match rules_of(entry).branch {
            BranchRule::Drop => false,
            BranchRule::Keep => is_above(entry),
            BranchRule::BoundOnly => is_above(entry) && entry_run(entry).is_some(),
            BranchRule::Special => match is_known(entry) {
                Some(KnownEntry::RestoredRead(read)) => summaries.contains(read.summary.as_str()),
                Some(KnownEntry::Summary(summary)) => {
                    let between = summary.run_id.is_none() && !summary.covers.runs.is_empty();
                    let affected = &summary.covers.affected_runs;
                    let kept = if between {
                        summary.id == through || affected.iter().all(|run| run_at(run) < reach)
                    } else {
                        is_above(entry)
                    };
                    if kept {
                        summaries.insert(&summary.id);
                    }
                    kept
                }
                Some(KnownEntry::Usage(usage)) => {
                    is_above(entry)
                        && usage.run_id.is_some()
                        && usage.purpose != Some(UsageEntryPurpose::Title)
                }
                None
                | Some(
                    KnownEntry::Message(_)
                    | KnownEntry::Step(_)
                    | KnownEntry::TurnEnd(_)
                    | KnownEntry::Notice(_)
                    | KnownEntry::Skipped(_)
                    | KnownEntry::Rotation(_)
                    | KnownEntry::Rewind(_)
                    | KnownEntry::FrontSent(_)
                    | KnownEntry::Custom(_)
                    | KnownEntry::Damaged(_),
                ) => unreachable!("no other kind is kept by code"),
            },
        };
        if keep {
            entries.push(entry.clone());
        }
    }
    let mut held = Thread {
        id: source.id.clone(),
        title: source.title.clone(),
        titled_by: source.titled_by,
        model: source.model.clone(),
        effort: source.effort.clone(),
        created_at: source.created_at,
        last_activity: source.last_activity,
        branched_from: None,
        converted_from: None,
        runs: source.runs.clone(),
        entries,
        pruned: None,
        slots: source.slots.clone(),
    };
    without_runs(&mut held, &dead);
    end_undo(&mut held);
    let kept: HashSet<&str> = held.entries.iter().filter_map(entry_run).collect();
    let runs = held
        .runs
        .iter()
        .filter(|run| kept.contains(run.id.as_str()))
        .map(|run| {
            let mut run = run.clone();
            run.from.get_or_insert_with(|| source.id.clone());
            run
        })
        .collect();
    let root = source
        .branched_from
        .as_ref()
        .map_or_else(|| source.id.clone(), |from| from.root.clone());
    Some(Thread {
        id: init.id.to_owned(),
        created_at: init.now,
        last_activity: init.now,
        branched_from: Some(ThreadBranchedFrom {
            thread: source.id.clone(),
            entry: through.to_owned(),
            root,
        }),
        runs,
        entries: held.entries.into_iter().map(unpaid).collect(),
        pruned: None,
        ..held
    })
}
