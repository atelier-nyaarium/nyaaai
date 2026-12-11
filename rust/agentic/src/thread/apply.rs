//! The one writer of a conversation record's core fields.
//!
//! Every check runs before any change, so a refused event leaves the thread as it was.

use std::collections::HashSet;

use nyaaai_contract::json::{Record, Value};
use nyaaai_contract::shape::{PathPart, Shape};
use nyaaai_contract::shapes::thread::{
    CoveredStep, CustomEntry, Entry, FrontSentEntry, KnownEntry, MessageEntry, MessageEntryTaken,
    NoticeEntry, RestoredReadEntry, RewindEntry, RotationEntry, SkippedEntry, Slots, StepEntry,
    StepPart, StoredCall, StoredCallError, StoredCallResult, SummaryEntry, Thread, ThreadRun,
    ThreadTitledBy, TurnEndEntry, UsageEntry, UsageEntryPurpose,
};
use nyaaai_contract::shapes::thread_event::{
    ReplaySkip, ReplaySkipWhy, Replayed, SlotHolder, ThreadEvent, ThreadEventCustom,
    ThreadEventMessageBound, ThreadEventMessagePrepared, ThreadEventMessageTaken,
    ThreadEventMessageWithdrawn, ThreadEventNotice, ThreadEventRewind, ThreadEventRunStarted,
    ThreadEventSlots, ThreadEventSummary, ThreadEventTitled, ThreadEventTitledBy,
    ThreadEventToolResult, ThreadEventUsage, ThreadEventUsagePurpose, ThreadRefusal,
};

use super::entries::{
    clearable, entry_id, fold_damaged, is_known, redoable, rewindable, rules_of, run_of,
    title_fence, uncompactable,
};
use super::kind_rules::{self, ApplyRule, KindRules, rules_of_known};
use super::prune::{end_undo, removed, removed_at, swept, visible_thoughts, without_covered};

type Applied = Result<(), ThreadRefusal>;

fn holds_id(thread: &Thread, id: &str) -> bool {
    thread
        .entries
        .iter()
        .any(|entry| entry_id(entry) == Some(id))
}

fn push(thread: &mut Thread, entry: KnownEntry) {
    thread.entries.push(Entry::KnownEntry(entry));
}

/// A run that still takes entries.
fn open_run<'a>(thread: &'a Thread, id: &str) -> Result<&'a ThreadRun, ThreadRefusal> {
    let run = run_of(thread, id).ok_or(ThreadRefusal::UnknownRun)?;
    match run.settled_at {
        None => Ok(run),
        Some(_) => Err(ThreadRefusal::SettledRun),
    }
}

/// Why the run an entry of these rules names refuses it.
fn run_refusal(thread: &Thread, rules: KindRules, run_id: Option<&str>) -> Applied {
    let Some(run_id) = run_id else {
        return Ok(());
    };
    match rules.apply {
        ApplyRule::OpenRun => {
            open_run(thread, run_id)?;
        }
        ApplyRule::AnyRun => {
            run_of(thread, run_id).ok_or(ThreadRefusal::UnknownRun)?;
        }
        ApplyRule::None | ApplyRule::Special => {}
    }
    Ok(())
}

/// Planned on a head that is gone, so it would never hold.
fn unplanned(thread: &Thread, after: Option<&str>) -> bool {
    after.is_some_and(|after| !holds_id(thread, after))
}

/// A new entry of a run.
fn run_entry(thread: &mut Thread, run_id: &str, id: &str, entry: KnownEntry) -> Applied {
    run_refusal(thread, rules_of_known(&entry), Some(run_id))?;
    if holds_id(thread, id) {
        return Err(ThreadRefusal::KnownId);
    }
    push(thread, entry);
    Ok(())
}

fn message_at(thread: &Thread, id: &str) -> Option<usize> {
    thread.entries.iter().position(
        |entry| matches!(entry, Entry::KnownEntry(KnownEntry::Message(message)) if message.id == id),
    )
}

fn message_mut(thread: &mut Thread, at: usize) -> Result<&mut MessageEntry, ThreadRefusal> {
    match &mut thread.entries[at] {
        Entry::KnownEntry(KnownEntry::Message(message)) => Ok(message),
        _ => Err(ThreadRefusal::UnknownMessage),
    }
}

fn held_message<'a>(
    thread: &'a Thread,
    id: &str,
) -> Result<(usize, &'a MessageEntry), ThreadRefusal> {
    let at = message_at(thread, id).ok_or(ThreadRefusal::UnknownMessage)?;
    match &thread.entries[at] {
        Entry::KnownEntry(KnownEntry::Message(message)) => Ok((at, message)),
        _ => Err(ThreadRefusal::UnknownMessage),
    }
}

fn step_at(thread: &Thread, run_id: &str, id: &str) -> Option<usize> {
    thread.entries.iter().position(|entry| {
        matches!(entry, Entry::KnownEntry(KnownEntry::Step(step)) if step.id == id && step.run_id == run_id)
    })
}

fn step_mut(thread: &mut Thread, at: usize) -> Result<&mut StepEntry, ThreadRefusal> {
    match &mut thread.entries[at] {
        Entry::KnownEntry(KnownEntry::Step(step)) => Ok(step),
        _ => Err(ThreadRefusal::UnknownStep),
    }
}

fn call_at(
    thread: &Thread,
    run_id: &str,
    step_id: &str,
    index: u64,
) -> Result<(usize, usize), ThreadRefusal> {
    if run_of(thread, run_id).is_none() {
        return Err(ThreadRefusal::UnknownRun);
    }
    let at = step_at(thread, run_id, step_id).ok_or(ThreadRefusal::UnknownStep)?;
    let Entry::KnownEntry(KnownEntry::Step(step)) = &thread.entries[at] else {
        return Err(ThreadRefusal::UnknownStep);
    };
    let part = step
        .parts
        .iter()
        .position(|part| matches!(part, StepPart::Call(call) if call.index == index))
        .ok_or(ThreadRefusal::UnknownStep)?;
    Ok((at, part))
}

fn call_mut(
    thread: &mut Thread,
    (at, part): (usize, usize),
) -> Result<&mut StoredCall, ThreadRefusal> {
    match &mut step_mut(thread, at)?.parts[part] {
        StepPart::Call(call) => Ok(call),
        _ => Err(ThreadRefusal::UnknownStep),
    }
}

/// An absent value removes the name. A holder left with no name keeps no slots.
fn slotted(slots: &mut Option<Slots>, name: &str, value: Option<Value>) {
    match value {
        Some(value) => slots.get_or_insert_default().insert(name, value),
        None => {
            if let Some(held) = slots.as_mut() {
                let mut kept = Record::new();
                for (key, each) in held.iter().filter(|(key, _)| *key != name) {
                    kept.insert(key, each.clone());
                }
                *held = kept;
            }
        }
    }
    if slots.as_ref().is_some_and(Record::is_empty) {
        *slots = None;
    }
}

fn same_runs(left: &[String], right: &[String]) -> bool {
    let held: HashSet<&str> = left.iter().map(String::as_str).collect();
    let wanted: HashSet<&str> = right.iter().map(String::as_str).collect();
    held.len() == wanted.len() && right.iter().all(|run| held.contains(run.as_str()))
}

fn retired(thread: &mut Thread, steps: &[CoveredStep]) {
    if steps.is_empty() {
        return;
    }
    for entry in &mut thread.entries {
        if let Entry::KnownEntry(KnownEntry::Step(step)) = entry
            && step.thoughts_retired.is_none()
            && steps
                .iter()
                .any(|held| held.run_id == step.run_id && held.step_id == step.id)
        {
            step.parts = visible_thoughts(std::mem::take(&mut step.parts));
            step.thoughts_retired = Some(());
        }
    }
}

fn prepared(thread: &mut Thread, event: ThreadEventMessagePrepared) -> Applied {
    let (at, message) = held_message(thread, &event.message)?;
    if message.run_id.is_some() {
        return Err(ThreadRefusal::BoundMessage);
    }
    let message = message_mut(thread, at)?;
    message.files = event.files;
    message.reminders = event.reminders;
    Ok(())
}

fn bound(thread: &mut Thread, event: ThreadEventMessageBound) -> Applied {
    let (at, message) = held_message(thread, &event.message)?;
    if message.run_id.is_some() {
        return Err(ThreadRefusal::BoundMessage);
    }
    open_run(thread, &event.run_id)?;
    let message = message_mut(thread, at)?;
    message.run_id = Some(event.run_id);
    message.starts_run = Some(event.starts_run);
    Ok(())
}

fn taken(thread: &mut Thread, event: ThreadEventMessageTaken) -> Applied {
    let (at, message) = held_message(thread, &event.message)?;
    let Some(run_id) = message.run_id.as_deref() else {
        return Err(ThreadRefusal::UnknownMessage);
    };
    if message.starts_run != Some(false) {
        return Err(ThreadRefusal::UnknownMessage);
    }
    if message.taken.is_some() {
        return Err(ThreadRefusal::TakenMessage);
    }
    if let Some(after) = &event.after
        && step_at(thread, run_id, after).is_none()
    {
        return Err(ThreadRefusal::UnknownStep);
    }
    message_mut(thread, at)?.taken = Some(MessageEntryTaken { after: event.after });
    Ok(())
}

/// An unbound message, or a join its run has not taken.
fn withdrawn(thread: &mut Thread, event: ThreadEventMessageWithdrawn) -> Applied {
    let (at, message) = held_message(thread, &event.message)?;
    if message.taken.is_some() {
        return Err(ThreadRefusal::TakenMessage);
    }
    if message.run_id.is_some() && message.starts_run != Some(false) {
        return Err(ThreadRefusal::BoundMessage);
    }
    removed_at(thread, at);
    Ok(())
}

/// Ends undo, as a message does.
fn run_started(thread: &mut Thread, event: ThreadEventRunStarted) -> Applied {
    if run_of(thread, &event.id).is_some() {
        return Err(ThreadRefusal::KnownRun);
    }
    if fold_damaged(thread) {
        return Err(ThreadRefusal::Damaged);
    }
    end_undo(thread);
    thread.runs.push(ThreadRun {
        id: event.id,
        model: event.model,
        effort: event.effort,
        started_at: event.at,
        live_at: None,
        stop_requested_at: None,
        settled_at: None,
        end: None,
        from: None,
        source: event.source,
        slots: event.slots,
    });
    Ok(())
}

/// Every run under the id.
fn with_run(thread: &mut Thread, id: &str, update: impl Fn(&mut ThreadRun)) {
    thread
        .runs
        .iter_mut()
        .filter(|run| run.id == id)
        .for_each(update);
}

/// Settles one call of a stored step, once; its run may have settled.
fn tool_result(thread: &mut Thread, event: ThreadEventToolResult) -> Applied {
    let held = call_at(thread, &event.run_id, &event.step_id, event.index)?;
    let call = call_mut(thread, held)?;
    if call.status.is_some() {
        return Err(ThreadRefusal::SettledCall);
    }
    call.status = Some(event.status);
    if event.effect.is_some() {
        call.effect = event.effect;
    }
    if let Some(error) = event.error {
        call.error = Some(StoredCallError {
            code: error.code,
            message: error.message,
            fix: error.fix,
        });
    }
    call.result = Some(StoredCallResult {
        text: event.result.text,
        is_error: event.result.is_error,
    });
    if let Some(slots) = event.slots {
        let merged = call.slots.get_or_insert_default();
        for (key, value) in slots.iter() {
            merged.insert(key, value.clone());
        }
    }
    Ok(())
}

/// The summary, its restored reads and the retired thoughts land together.
fn summary(thread: &mut Thread, event: ThreadEventSummary) -> Applied {
    if unplanned(thread, event.after.as_deref()) {
        return Err(ThreadRefusal::Stale);
    }
    run_refusal(thread, kind_rules::SUMMARY, event.run_id.as_deref())?;
    let ids: Vec<&str> = std::iter::once(event.id.as_str())
        .chain(event.restored.iter().map(|read| read.id.as_str()))
        .collect();
    let unique: HashSet<&str> = ids.iter().copied().collect();
    if unique.len() != ids.len() || ids.iter().any(|id| holds_id(thread, id)) {
        return Err(ThreadRefusal::KnownId);
    }
    push(
        thread,
        KnownEntry::Summary(SummaryEntry {
            id: event.id.clone(),
            at: event.at,
            run_id: event.run_id.clone(),
            text: event.text,
            covers: event.covers,
            after: event.after,
            tokens: event.tokens,
            cost: event.cost,
            dropped: event.dropped,
        }),
    );
    for read in event.restored {
        push(
            thread,
            KnownEntry::RestoredRead(RestoredReadEntry {
                id: read.id,
                at: event.at,
                run_id: event.run_id.clone(),
                summary: event.id.clone(),
                call_id: read.call_id,
                tool: read.tool,
                arguments: read.arguments,
                text: read.text,
                is_error: read.is_error,
                effect: read.effect,
            }),
        );
    }
    retired(thread, &event.retired);
    Ok(())
}

fn usage_purpose(purpose: ThreadEventUsagePurpose) -> UsageEntryPurpose {
    match purpose {
        ThreadEventUsagePurpose::Title => UsageEntryPurpose::Title,
        ThreadEventUsagePurpose::Failed => UsageEntryPurpose::Failed,
        ThreadEventUsagePurpose::Summary => UsageEntryPurpose::Summary,
    }
}

/// A title spend may follow its run's settling.
fn usage(thread: &mut Thread, event: ThreadEventUsage) -> Applied {
    if let Some(run_id) = &event.run_id {
        let run = run_of(thread, run_id).ok_or(ThreadRefusal::UnknownRun)?;
        if run.settled_at.is_some() && event.purpose != Some(ThreadEventUsagePurpose::Title) {
            return Err(ThreadRefusal::SettledRun);
        }
    }
    if holds_id(thread, &event.id) {
        return Err(ThreadRefusal::KnownId);
    }
    push(
        thread,
        KnownEntry::Usage(UsageEntry {
            id: event.id,
            at: event.at,
            run_id: event.run_id,
            tokens: event.tokens,
            cost: event.cost,
            model: event.model,
            finish: event.finish,
            provider: event.provider,
            generation: event.generation,
            purpose: event.purpose.map(usage_purpose),
        }),
    );
    Ok(())
}

/// A notice under a held id replaces that notice in place.
fn notice(thread: &mut Thread, event: ThreadEventNotice) -> Applied {
    run_refusal(thread, kind_rules::NOTICE, Some(&event.run_id))?;
    let Some(at) = thread
        .entries
        .iter()
        .position(|entry| entry_id(entry) == Some(event.id.as_str()))
    else {
        push(
            thread,
            KnownEntry::Notice(NoticeEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                notice: event.notice,
            }),
        );
        return Ok(());
    };
    match &mut thread.entries[at] {
        Entry::KnownEntry(KnownEntry::Notice(stored)) if stored.run_id == event.run_id => {
            stored.notice = event.notice;
            Ok(())
        }
        _ => Err(ThreadRefusal::KnownId),
    }
}

fn rewind(thread: &mut Thread, event: ThreadEventRewind) -> Applied {
    let runs = rewindable(thread, &event.entry).ok_or(ThreadRefusal::NotRewindable)?;
    if !same_runs(&runs, &event.runs) {
        return Err(ThreadRefusal::Stale);
    }
    if holds_id(thread, &event.id) {
        return Err(ThreadRefusal::KnownId);
    }
    push(
        thread,
        KnownEntry::Rewind(RewindEntry {
            id: event.id,
            at: event.at,
            entry: event.entry,
            runs,
            slots: event.slots,
        }),
    );
    Ok(())
}

/// A person's title always lands; a model's needs an untitled thread and its fence.
fn titled(thread: &mut Thread, event: ThreadEventTitled) -> Applied {
    if event.by == ThreadEventTitledBy::Model {
        let now = title_fence(thread);
        let (Some(fence), Some(now), None) = (&event.fence, now, thread.titled_by) else {
            return Err(ThreadRefusal::Stale);
        };
        if now.first != fence.first {
            return Err(ThreadRefusal::Stale);
        }
    }
    thread.title = event.title;
    thread.titled_by = Some(match event.by {
        ThreadEventTitledBy::Person => ThreadTitledBy::Person,
        ThreadEventTitledBy::Model => ThreadTitledBy::Model,
    });
    Ok(())
}

/// Applies the event, or says why nothing changed.
pub fn apply_event(thread: &mut Thread, event: ThreadEvent) -> Applied {
    match event {
        ThreadEvent::Message(event) => {
            if holds_id(thread, &event.id) {
                return Err(ThreadRefusal::KnownId);
            }
            end_undo(thread);
            thread.last_activity = event.at;
            push(
                thread,
                KnownEntry::Message(MessageEntry {
                    id: event.id,
                    at: event.at,
                    run_id: None,
                    engine: event.engine,
                    text: event.text,
                    files: event.files,
                    reminders: event.reminders,
                    starts_run: None,
                    taken: None,
                    slots: event.slots,
                }),
            );
            Ok(())
        }
        ThreadEvent::MessagePrepared(event) => prepared(thread, event),
        ThreadEvent::MessageBound(event) => bound(thread, event),
        ThreadEvent::MessageTaken(event) => taken(thread, event),
        ThreadEvent::MessageWithdrawn(event) => withdrawn(thread, event),
        ThreadEvent::RunStarted(event) => run_started(thread, event),
        ThreadEvent::RunLive(event) => {
            open_run(thread, &event.run_id)?;
            with_run(thread, &event.run_id, |run| run.live_at = Some(event.at));
            Ok(())
        }
        ThreadEvent::StopRequested(event) => {
            open_run(thread, &event.run_id)?;
            with_run(thread, &event.run_id, |run| {
                run.stop_requested_at.get_or_insert(event.at);
            });
            Ok(())
        }
        ThreadEvent::RunSettled(event) => {
            open_run(thread, &event.run_id)?;
            with_run(thread, &event.run_id, |run| {
                run.settled_at = Some(event.at);
                run.end = Some(event.end);
            });
            Ok(())
        }
        ThreadEvent::StepEnded(event) => {
            let (run_id, id) = (event.run_id.clone(), event.id.clone());
            let step = StepEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                producer: event.producer,
                parts: event.parts,
                finish: event.finish,
                tokens: event.tokens,
                cost: event.cost,
                generation: event.generation,
                thoughts_retired: None,
            };
            run_entry(thread, &run_id, &id, KnownEntry::Step(step))
        }
        ThreadEvent::ToolResult(event) => tool_result(thread, event),
        ThreadEvent::Summary(event) => summary(thread, event),
        ThreadEvent::Rotation(event) => {
            if unplanned(thread, event.after.as_deref()) {
                return Err(ThreadRefusal::Stale);
            }
            let (run_id, id) = (event.run_id.clone(), event.id.clone());
            let rotation = RotationEntry {
                id: event.id,
                at: event.at,
                run_id: Some(event.run_id),
                covers: event.covers,
                after: event.after,
            };
            run_entry(thread, &run_id, &id, KnownEntry::Rotation(rotation))
        }
        ThreadEvent::Skipped(event) => {
            let (run_id, id) = (event.run_id.clone(), event.id.clone());
            let skipped = SkippedEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                step_id: event.step_id,
                entry: event.entry,
                label: event.label,
                reason: event.reason,
            };
            run_entry(thread, &run_id, &id, KnownEntry::Skipped(skipped))
        }
        ThreadEvent::TurnEnd(event) => {
            let (run_id, id) = (event.run_id.clone(), event.id.clone());
            let end = TurnEndEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                outcome: event.outcome,
                answer: event.answer,
                question: event.question,
                issues: event.issues,
                last: event.last,
            };
            run_entry(thread, &run_id, &id, KnownEntry::TurnEnd(end))
        }
        ThreadEvent::FrontSent(event) => {
            let (run_id, id) = (event.run_id.clone(), event.id.clone());
            let sent = FrontSentEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                front: event.front,
                fixed: event.fixed,
                history: event.history,
                lifetime_ms: event.lifetime_ms,
            };
            run_entry(thread, &run_id, &id, KnownEntry::FrontSent(sent))
        }
        ThreadEvent::ThoughtsRetired(event) => {
            retired(thread, &event.steps);
            Ok(())
        }
        ThreadEvent::Usage(event) => usage(thread, event),
        ThreadEvent::Notice(event) => notice(thread, event),
        ThreadEvent::Rewind(event) => rewind(thread, event),
        ThreadEvent::Redo(event) => {
            if redoable(thread) != Some(event.rewind.as_str()) {
                return Err(ThreadRefusal::NotRedoable);
            }
            removed(
                thread,
                |entry| matches!(is_known(entry), Some(KnownEntry::Rewind(rewind)) if rewind.id == event.rewind),
            );
            Ok(())
        }
        ThreadEvent::Uncompact(event) => {
            if uncompactable(thread) != Some(event.summary.as_str()) {
                return Err(ThreadRefusal::Stale);
            }
            removed(thread, |entry| entry_id(entry) == Some(&event.summary));
            swept(thread);
            Ok(())
        }
        ThreadEvent::Clear(event) => {
            let summary = clearable(thread, &event.summary)
                .cloned()
                .ok_or(ThreadRefusal::Stale)?;
            without_covered(thread, summary);
            Ok(())
        }
        ThreadEvent::Titled(event) => titled(thread, event),
        ThreadEvent::Configured(event) => {
            thread.model = Some(event.model);
            thread.effort = event.effort;
            Ok(())
        }
        ThreadEvent::Custom(event) => custom(thread, event),
        ThreadEvent::Slots(event) => slots(thread, event),
    }
}

/// A held id of the same owner and run replaces that entry's payload in place.
fn custom(thread: &mut Thread, event: ThreadEventCustom) -> Applied {
    run_refusal(thread, kind_rules::CUSTOM, event.run_id.as_deref())?;
    let Some(at) = thread
        .entries
        .iter()
        .position(|entry| entry_id(entry) == Some(event.id.as_str()))
    else {
        push(
            thread,
            KnownEntry::Custom(CustomEntry {
                id: event.id,
                at: event.at,
                run_id: event.run_id,
                owner: event.owner,
                payload: event.payload,
            }),
        );
        return Ok(());
    };
    match &mut thread.entries[at] {
        Entry::KnownEntry(KnownEntry::Custom(stored))
            if stored.owner == event.owner && stored.run_id == event.run_id =>
        {
            stored.payload = event.payload;
            Ok(())
        }
        _ => Err(ThreadRefusal::KnownId),
    }
}

/// Sets one name on the thread, a run, a message or rewind, or a call.
fn slots(thread: &mut Thread, event: ThreadEventSlots) -> Applied {
    let ThreadEventSlots { on, name, value } = event;
    match on {
        SlotHolder::Thread(_) => slotted(&mut thread.slots, &name, value),
        SlotHolder::Run(run) => {
            if run_of(thread, &run.id).is_none() {
                return Err(ThreadRefusal::UnknownRun);
            }
            with_run(thread, &run.id, |held| {
                slotted(&mut held.slots, &name, value.clone());
            });
        }
        SlotHolder::Entry(entry) => {
            let at = thread
                .entries
                .iter()
                .position(|held| entry_id(held) == Some(entry.id.as_str()))
                .ok_or(ThreadRefusal::UnknownEntry)?;
            let held = &mut thread.entries[at];
            if !rules_of(held).slots {
                return Err(ThreadRefusal::UnknownEntry);
            }
            match held {
                Entry::KnownEntry(KnownEntry::Message(message)) => {
                    slotted(&mut message.slots, &name, value);
                }
                Entry::KnownEntry(KnownEntry::Rewind(rewind)) => {
                    slotted(&mut rewind.slots, &name, value);
                }
                Entry::RawEntry(_)
                | Entry::KnownEntry(
                    KnownEntry::Step(_)
                    | KnownEntry::Usage(_)
                    | KnownEntry::TurnEnd(_)
                    | KnownEntry::Notice(_)
                    | KnownEntry::Skipped(_)
                    | KnownEntry::Summary(_)
                    | KnownEntry::Rotation(_)
                    | KnownEntry::RestoredRead(_)
                    | KnownEntry::FrontSent(_)
                    | KnownEntry::Custom(_)
                    | KnownEntry::Damaged(_),
                ) => unreachable!("no other kind holds slots"),
            }
        }
        SlotHolder::Call(call) => {
            let held = call_at(thread, &call.run_id, &call.step_id, call.index)?;
            slotted(&mut call_mut(thread, held)?.slots, &name, value);
        }
    }
    Ok(())
}

/// Every event or none, stopping at the first refusal.
pub fn apply_events(thread: &mut Thread, events: impl IntoIterator<Item = ThreadEvent>) -> Applied {
    let mut held = thread.clone();
    for event in events {
        apply_event(&mut held, event)?;
    }
    *thread = held;
    Ok(())
}

/// A failure at `kind` of an object whose `kind` is text.
fn unknown_kind(raw: &Value, path: &[PathPart]) -> bool {
    matches!(path, [PathPart::Key(key)] if key == "kind")
        && raw
            .as_object()
            .and_then(|object| object.get("kind"))
            .is_some_and(|kind| kind.as_str().is_some())
}

/// Loads a log: each stored event in turn. One this build cannot read or apply is skipped and listed.
pub fn replay(mut thread: Thread, events: &[Value]) -> Replayed {
    let mut skipped = Vec::new();
    for (at, raw) in events.iter().enumerate() {
        let at = at as u64;
        let event = match ThreadEvent::decode(raw) {
            Ok(event) => event,
            Err(refused) => {
                let why = if unknown_kind(raw, &refused.path) {
                    ReplaySkipWhy::UnknownKind
                } else {
                    ReplaySkipWhy::Malformed
                };
                skipped.push(ReplaySkip {
                    at,
                    why,
                    refusal: None,
                });
                continue;
            }
        };
        if let Err(refusal) = apply_event(&mut thread, event) {
            skipped.push(ReplaySkip {
                at,
                why: ReplaySkipWhy::Refused,
                refusal: Some(refusal),
            });
        }
    }
    Replayed { thread, skipped }
}
