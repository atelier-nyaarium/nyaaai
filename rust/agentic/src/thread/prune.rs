//! Deleting what can no longer come back.

use std::collections::HashSet;

use nyaaai_contract::shapes::step::ThoughtPart;
use nyaaai_contract::shapes::thread::{
    Coverage, Entry, KnownEntry, Spend, StepPart, StepTokens, SummaryEntry, Thread,
};
use nyaaai_contract::shapes::usage::Cost;

use super::entries::{
    call_key, entry_id, entry_run, is_known, known_entries, rewound_runs, rules_of, standing_of,
    step_calls,
};

fn add_tokens(left: Option<&StepTokens>, right: Option<&StepTokens>) -> Option<StepTokens> {
    let (Some(left), Some(right)) = (left, right) else {
        return left.or(right).cloned();
    };
    let cached = match (left.cached, right.cached) {
        (None, None) => None,
        (left, right) => Some(left.unwrap_or(0.0) + right.unwrap_or(0.0)),
    };
    Some(StepTokens {
        input: left.input + right.input,
        output: left.output + right.output,
        cached,
    })
}

/// An unpriced side adds nothing.
fn add_cost(left: Option<&Cost>, right: Option<&Cost>) -> Option<Cost> {
    let (Some(left), Some(right)) = (left, right) else {
        return left.or(right).cloned();
    };
    if left.unpriced.is_some() {
        return Some(right.clone());
    }
    if right.unpriced.is_some() {
        return Some(left.clone());
    }
    Some(Cost {
        usd: left.usd + right.usd,
        estimated: left.estimated || right.estimated,
        unpriced: None,
    })
}

/// What a row cost.
pub fn spend_of(entry: &Entry) -> Option<Spend> {
    if !rules_of(entry).spend {
        return None;
    }
    let (tokens, cost) = match is_known(entry)? {
        KnownEntry::Step(held) => (&held.tokens, &held.cost),
        KnownEntry::Usage(held) => (&held.tokens, &held.cost),
        KnownEntry::Summary(held) => (&held.tokens, &held.cost),
        KnownEntry::Message(_)
        | KnownEntry::TurnEnd(_)
        | KnownEntry::Notice(_)
        | KnownEntry::Skipped(_)
        | KnownEntry::Rotation(_)
        | KnownEntry::RestoredRead(_)
        | KnownEntry::Rewind(_)
        | KnownEntry::FrontSent(_)
        | KnownEntry::Custom(_)
        | KnownEntry::Damaged(_) => unreachable!("no other kind is paid for"),
    };
    Some(Spend {
        tokens: tokens.clone(),
        cost: cost.clone(),
    })
}

/// Both spends together.
pub fn added(total: Option<&Spend>, spend: Option<&Spend>) -> Option<Spend> {
    let tokens = add_tokens(
        total.and_then(|held| held.tokens.as_ref()),
        spend.and_then(|held| held.tokens.as_ref()),
    );
    let cost = add_cost(
        total.and_then(|held| held.cost.as_ref()),
        spend.and_then(|held| held.cost.as_ref()),
    );
    if tokens.is_none() && cost.is_none() {
        return None;
    }
    Some(Spend { tokens, cost })
}

/// Drops the rows `gone` names; their spend joins `pruned`. True when any went.
pub fn removed(thread: &mut Thread, mut gone: impl FnMut(&Entry) -> bool) -> bool {
    let mut pruned = thread.pruned.clone();
    let before = thread.entries.len();
    let entries = std::mem::take(&mut thread.entries);
    thread.entries = entries
        .into_iter()
        .filter(|entry| {
            if !gone(entry) {
                return true;
            }
            pruned = added(pruned.as_ref(), spend_of(entry).as_ref());
            false
        })
        .collect();
    if thread.entries.len() == before {
        return false;
    }
    if pruned.is_some() {
        thread.pruned = pruned;
    }
    true
}

/// Drops the row at this place.
pub fn removed_at(thread: &mut Thread, at: usize) -> bool {
    let mut index = 0;
    removed(thread, |_| {
        let hit = index == at;
        index += 1;
        hit
    })
}

fn compaction(entry: &Entry) -> Option<(&Option<String>, &Coverage)> {
    match is_known(entry)? {
        KnownEntry::Summary(held) => Some((&held.after, &held.covers)),
        KnownEntry::Rotation(held) => Some((&held.after, &held.covers)),
        _ => None,
    }
}

fn compaction_mut(entry: &mut Entry) -> Option<(&mut Option<String>, &mut Coverage)> {
    match entry {
        Entry::KnownEntry(KnownEntry::Summary(held)) => Some((&mut held.run_id, &mut held.covers)),
        Entry::KnownEntry(KnownEntry::Rotation(held)) => Some((&mut held.run_id, &mut held.covers)),
        _ => None,
    }
}

fn ids_of(thread: &Thread) -> HashSet<Option<String>> {
    thread
        .entries
        .iter()
        .map(|entry| entry_id(entry).map(str::to_owned))
        .collect()
}

fn named(ids: &HashSet<Option<String>>, id: &str) -> bool {
    ids.contains(&Some(id.to_owned()))
}

/// A summary or rotation planned on a row that is gone never holds again; nor do a gone summary's reads.
pub fn swept(thread: &mut Thread) {
    loop {
        let ids = ids_of(thread);
        let any = removed(thread, |entry| {
            if let Some((after, _)) = compaction(entry) {
                return after.as_deref().is_some_and(|after| !named(&ids, after));
            }
            matches!(is_known(entry), Some(KnownEntry::RestoredRead(read)) if !named(&ids, &read.summary))
        });
        if !any {
            return;
        }
    }
}

/// Runs and their rows. A summary or rotation made in one, covering only live runs, stays without its run.
pub fn without_runs(thread: &mut Thread, dead: &HashSet<String>) {
    if dead.is_empty() {
        return;
    }
    removed(thread, |entry| {
        if let Some((_, covers)) = compaction(entry) {
            return covers.affected_runs.iter().any(|run| dead.contains(run));
        }
        if let Some(KnownEntry::Rewind(rewind)) = is_known(entry) {
            return rewind.runs.iter().any(|run| dead.contains(run));
        }
        entry_run(entry).is_some_and(|run| dead.contains(run))
    });
    for entry in &mut thread.entries {
        if let Some((run_id, _)) = compaction_mut(entry)
            && run_id.as_ref().is_some_and(|run| dead.contains(run))
        {
            *run_id = None;
        }
    }
    thread.runs.retain(|run| !dead.contains(&run.id));
}

/// Undo ends: rewound runs go with their rows, and a replaced summary's reads.
pub fn end_undo(thread: &mut Thread) {
    let rewound: HashSet<String> = rewound_runs(thread)
        .into_iter()
        .map(str::to_owned)
        .collect();
    without_runs(thread, &rewound);
    let standing = standing_of(thread).summary.map(|held| held.id);
    removed(
        thread,
        |entry| matches!(is_known(entry), Some(KnownEntry::RestoredRead(read)) if Some(&read.summary) != standing.as_ref()),
    );
    swept(thread);
}

/// Deletes the runs a summary covers and every compaction before it. The summary then leads the thread.
pub fn without_covered(thread: &mut Thread, mut summary: SummaryEntry) {
    let dead: HashSet<String> = summary.covers.runs.iter().cloned().collect();
    let before: HashSet<String> = thread
        .entries
        .iter()
        .take_while(|entry| entry_id(entry) != Some(&summary.id))
        .filter(|entry| compaction(entry).is_some())
        .filter_map(|entry| entry_id(entry).map(str::to_owned))
        .collect();
    let gone: HashSet<String> = known_entries(thread)
        .filter_map(|entry| match entry {
            KnownEntry::Step(step) if dead.contains(&step.run_id) => Some(step),
            _ => None,
        })
        .flat_map(|step| {
            step_calls(step)
                .into_iter()
                .map(|call| call_key(&step.id, call.index))
        })
        .collect();
    let uncover = |covers: &mut Coverage| {
        covers.runs.retain(|run| !dead.contains(run));
        covers.steps.retain(|step| !dead.contains(&step.run_id));
        covers
            .messages
            .retain(|message| !dead.contains(&message.run_id));
        covers.affected_runs.retain(|run| !dead.contains(run));
        covers.elided.retain(|key| !gone.contains(key));
    };
    removed(thread, |entry| match is_known(entry) {
        Some(KnownEntry::RestoredRead(read)) => before.contains(&read.summary),
        _ => compaction(entry).is_some() && entry_id(entry).is_some_and(|id| before.contains(id)),
    });
    for entry in &mut thread.entries {
        if let Some((_, covers)) = compaction_mut(entry) {
            uncover(covers);
        }
    }
    without_runs(thread, &dead);
    uncover(&mut summary.covers);
    summary.after = None;
    thread
        .entries
        .retain(|entry| entry_id(entry) != Some(&summary.id));
    thread
        .entries
        .insert(0, Entry::KnownEntry(KnownEntry::Summary(summary)));
}

/// Thoughts that never go back keep only their visible text.
pub fn visible_thoughts(parts: Vec<StepPart>) -> Vec<StepPart> {
    parts
        .into_iter()
        .filter_map(|part| {
            let StepPart::Thought(thought) = part else {
                return Some(part);
            };
            let segments = thought.segments.filter(|held| !held.is_empty())?;
            Some(StepPart::Thought(ThoughtPart {
                type_: thought.type_,
                segments: Some(segments),
                opaque: None,
                id: None,
                format: None,
                index: None,
                anchor: None,
            }))
        })
        .collect()
}
