//! Folds history that no longer fits into a summary, and runs the reads it still needs again.

use std::collections::HashSet;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::json::{Value, canonical_json, parse_json};
use nyaaai_contract::shapes::conversation::{
    AnswerSpec, CompactionModel, ConversationRefusal, LiveFrame, LiveFrameToolCancelled,
    PromptSection, ToolCall,
};
use nyaaai_contract::shapes::health::Notice;
use nyaaai_contract::shapes::history::{
    History, HistoryMessagesMessagesItem, HistoryPart, HistoryRead, HistoryRun, HistoryStep,
    VisibleFile,
};
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::provider::NoticeKind;
use nyaaai_contract::shapes::reminder::PinnedItem;
use nyaaai_contract::shapes::thread::{
    CallEffect, Coverage, CoveredStep, Entry, KnownEntry, SkippedEntry, Spend, Thread, TurnOutcome,
    UsageEntry,
};
use nyaaai_contract::shapes::thread_event::{
    RestoredRead, ThreadEvent, ThreadEventNotice, ThreadEventRotation, ThreadEventSkipped,
    ThreadEventSummary, ThreadEventUsage, ThreadEventUsagePurpose,
};
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::text::{head_of, text_length, trim_text};

use super::answer::unfenced;
use super::ask::{AskDeps, Live, Question, ask, question_parts};
use super::budget::{
    Budget, Measured, RequestSizer, SizedView, budget_of, fixed_tokens_of, floating_tokens_of,
    history_chars, limit_of, tightest,
};
use super::conversation::{ConversationError, ConversationHost, Ready, Refused, RunPort};
use super::front::pinned_text;
use super::port::{RunEnded, STOPPED, asked, ended, ended_as, refused};
use super::results::cut_answer;
use super::rotation::{
    PlanCover, Rotation, cap_summary_to_budget, chunk_at, merge_coverage, plan_rotation,
    same_coverage,
};
use super::tools::{CheckedInput, Listed, checked_input};
use crate::lifecycle::lifecycle::{Ended, RunRoute, empty_notice, too_long, too_long_notice};
use crate::models::uses::COMPACTION;
use crate::prompts::{
    RESULT_ELIDED, SUMMARY_RESTORE, history_summary, not_restored, skills_current, summary_input,
    summary_skills, summary_system,
};
use crate::provider::resolver::{Planned, Resolved};
use crate::thread::branch::{BranchInit, branch_of};
use crate::thread::effects::{calls_of, file_key, visible_files_of};
use crate::thread::entries::{
    call_key, entry_id, entry_run, is_known, known_entries, placed_entries, rules_of, runs_above,
    step_calls,
};
use crate::thread::fold::{RunItem, history_of, lasting_of, lasting_text, read_turns, run_order};
use crate::thread::prune::{added, spend_of};
use crate::usage::meter::on_behalf_of;

////////////////////////////////
//  Interfaces & Types

pub struct SummaryDeps {
    pub ask: AskDeps,
    /// The conversation's.
    pub tag: CallTag,
    pub sizer: RequestSizer,
    pub signal: CancelToken,
    /// Ready when the asker is at rest. Every request waits for it.
    pub ready: Option<Ready>,
    pub live: Option<Live>,
}

struct SummaryWork<'a> {
    model: &'a CompactionModel,
    /// The standing summary.
    previous: Option<&'a str>,
    runs: &'a [HistoryRun],
    elided: &'a HashSet<String>,
    /// Reads it may choose from, numbered from 1.
    candidates: Vec<&'a str>,
    /// What the conversation's budget leaves a summary.
    summary_tokens: f64,
    /// The loaded skills it chooses from.
    skills: Option<&'a [String]>,
}

/// A failed request, or a skipped provider.
enum Row {
    Usage(ThreadEventUsage),
    Skipped(ThreadEventSkipped),
}

/// What a summary cost, however it ended.
#[derive(Default)]
struct Paid {
    /// The steps that answered.
    spend: Option<Spend>,
    rows: Vec<Row>,
}

/// What a summary came to.
enum SummaryEnd {
    Stopped,
    Threw(ConversationError),
    Failed(Box<Notice>),
    /// It answered nothing usable.
    Empty,
    Done(Made),
}

struct Made {
    text: String,
    /// Candidate numbers.
    restore: Vec<f64>,
    /// The loaded skills it named. Undefined: it named none it could read.
    keep: Option<Vec<String>>,
    max_chars: usize,
}

/// A read the engine may run again.
struct Read {
    tool: String,
    /// Of the tool it was held to.
    shape: String,
    input: Value,
    /// Names it: the tool, then its input.
    text: String,
}

/// Reads out of view after a compaction.
struct Lost {
    pinned: Vec<Read>,
    others: Vec<Read>,
}

/// What came of the reads a compaction runs again.
struct Restored<'a> {
    restored: Vec<HistoryRead>,
    /// Those that did not fit or run.
    left: Vec<&'a Read>,
    failure: Option<ConversationError>,
}

/// History a step may send, or how the run ended instead.
pub enum Fitted {
    History {
        history: Box<History>,
        floating_chars: usize,
    },
    Ended(RunEnded),
}

pub struct ThroughWork<'a> {
    pub thread: &'a Thread,
    pub row: &'a str,
    /// The conversation's.
    pub use_: &'a ModelUse,
    pub host: &'a dyn ConversationHost,
}

/// `rows` are to be stored, whatever came of it.
pub struct Through {
    pub rows: Vec<ThreadEventUsage>,
    pub end: ThroughEnd,
}

pub enum ThroughEnd {
    Done {
        covers: Vec<String>,
        text: String,
        spend: Spend,
    },
    Refused(Box<Refused>),
    Threw(ConversationError),
}

////////////////////////////////
//  Constants

/// Of what a compaction may restore, for one pinned read.
const PINNED_SHARE: f64 = 0.25;

/// Of the summary, for the reads it could not restore.
const OMITTED_SHARE: f64 = 0.25;

const NONE: &str = "None";

/// Of the pool, for loaded skills when a summary names none.
const SKILLS_SHARE: f64 = 0.1;

const RESTORE: &str = "\"restore\":{\"type\":\"array\",\"items\":{\"type\":\"integer\"}}";

const SKILLS: &str = "\"skills\":{\"type\":\"array\",\"items\":{\"type\":\"string\"}}";

////////////////////////////////
//  Functions & Helpers

fn answer_spec(schema: &str) -> AnswerSpec {
    let Some(Value::Object(schema)) = parse_json(schema) else {
        panic!("the summary's schema is an object");
    };
    AnswerSpec {
        name: "summary".to_owned(),
        schema,
    }
}

/// The summary, with the reads to restore and the skills to keep where it is asked for them.
fn answer_of(restores: bool, skills: bool) -> AnswerSpec {
    let mut properties = vec!["\"summary\":{\"type\":\"string\"}".to_owned()];
    let mut required = vec!["\"summary\"".to_owned()];
    if restores {
        properties.push(RESTORE.to_owned());
        required.push("\"restore\"".to_owned());
    }
    if skills {
        properties.push(SKILLS.to_owned());
        required.push("\"skills\"".to_owned());
    }
    answer_spec(&format!(
        "{{\"type\":\"object\",\"properties\":{{{}}},\"required\":[{}],\"additionalProperties\":false}}",
        properties.join(","),
        required.join(",")
    ))
}

/// The loaded skills an answer names, each once. Undefined: it holds no list.
fn kept_in(answer: Option<&Value>, loaded: &[String]) -> Option<Vec<String>> {
    let named = answer?.as_object()?.get("skills")?;
    let named = named.as_array()?;
    Some(
        loaded
            .iter()
            .filter(|skill| {
                named
                    .iter()
                    .any(|held| held.as_str() == Some(skill.as_str()))
            })
            .cloned()
            .collect(),
    )
}

fn step_text(step: &HistoryStep, elided: &HashSet<String>) -> Vec<String> {
    let said: String = step
        .parts
        .iter()
        .filter_map(|part| match part {
            HistoryPart::Text(held) => Some(held.text.as_str()),
            _ => None,
        })
        .collect();
    let mut lines = Vec::new();
    if !said.is_empty() {
        lines.push(format!("ASSISTANT: {said}"));
    }
    lines.extend(calls_of(step).map(|call| format!("TOOL CALL {}: {}", call.tool, call.arguments)));
    lines.extend(calls_of(step).map(|call| {
        let result = if elided.contains(&call_key(&step.id, call.index)) {
            RESULT_ELIDED
        } else {
            &call.result
        };
        format!("TOOL RESULT {}: {result}", call.tool)
    }));
    lines
}

/// Includes user text and engine messages with lasting reminders.
fn message_line(message: &HistoryMessagesMessagesItem) -> Option<String> {
    if message.engine.is_none() {
        return Some(format!("USER: {}", lasting_text(message)));
    }
    lasting_of(message)
        .next()
        .is_some()
        .then(|| lasting_text(message))
}

/// Summarizer turns omit thoughts.
fn turns_text(runs: &[HistoryRun], elided: &HashSet<String>) -> String {
    runs.iter()
        .map(|run| {
            run_order(run)
                .into_iter()
                .flat_map(|item| match item {
                    RunItem::Step(step) => step_text(step, elided),
                    RunItem::Messages(part) => {
                        part.messages.iter().filter_map(message_line).collect()
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The summary an answer holds, also one its schema refused.
fn summary_in(answer: Option<&Value>) -> Option<String> {
    answer?.get("summary")?.as_str().map(str::to_owned)
}

fn or_none(text: &str) -> &str {
    if text.is_empty() { NONE } else { text }
}

/// The most a slot holding `text` sends.
fn slot_length(text: &str) -> usize {
    text_length(text).max(text_length(NONE))
}

/// Spaces after `text` up to `length` units.
fn padded(text: &str, length: usize) -> String {
    format!(
        "{text}{}",
        " ".repeat(length.saturating_sub(text_length(text)))
    )
}

/// The view with the smallest pool.
pub(super) fn tightest_of(run: &RunRoute, candidates: &[Resolved]) -> Option<SizedView> {
    let mut sized: Vec<SizedView> = run
        .sizing(candidates)
        .into_iter()
        .map(|route| SizedView::from(&route.view))
        .collect();
    let at = tightest(&sized.iter().collect::<Vec<_>>())?;
    Some(sized.swap_remove(at))
}

fn usage_row(entry: &UsageEntry) -> ThreadEventUsage {
    let held = entry.clone();
    ThreadEventUsage {
        id: held.id,
        run_id: None,
        at: held.at,
        tokens: held.tokens,
        cost: held.cost,
        model: held.model,
        finish: held.finish,
        provider: held.provider,
        generation: held.generation,
        purpose: held
            .purpose
            .and_then(|purpose| ThreadEventUsagePurpose::parse(purpose.as_str())),
    }
}

/// Its step is in no record.
fn skipped_row(entry: &SkippedEntry) -> ThreadEventSkipped {
    let held = entry.clone();
    ThreadEventSkipped {
        id: held.id,
        run_id: held.run_id,
        at: held.at,
        step_id: None,
        entry: held.entry,
        label: held.label,
        reason: held.reason,
    }
}

fn carried_row(entry: &Entry) -> Row {
    match is_known(entry) {
        Some(KnownEntry::Usage(held)) => Row::Usage(usage_row(held)),
        Some(KnownEntry::Skipped(held)) => Row::Skipped(skipped_row(held)),
        None
        | Some(
            KnownEntry::Message(_)
            | KnownEntry::Step(_)
            | KnownEntry::TurnEnd(_)
            | KnownEntry::Notice(_)
            | KnownEntry::Summary(_)
            | KnownEntry::Rotation(_)
            | KnownEntry::RestoredRead(_)
            | KnownEntry::Rewind(_)
            | KnownEntry::FrontSent(_)
            | KnownEntry::Custom(_)
            | KnownEntry::Damaged(_),
        ) => unreachable!("no other kind is carried"),
    }
}

/// Asks the compaction model for one summary, in pieces when the turns outgrow its window.
async fn summarized(d: SummaryDeps, work: SummaryWork<'_>) -> (Paid, SummaryEnd) {
    let mut paid = Paid::default();
    let end = summary_end(&d, &work, &mut paid).await;
    (paid, end)
}

async fn summary_end(d: &SummaryDeps, work: &SummaryWork<'_>, paid: &mut Paid) -> SummaryEnd {
    let engine = &d.ask.engine;
    let model = &work.model.model;
    let routes = match ended(&d.signal, || engine.routes(model, &COMPACTION)).await {
        None => return SummaryEnd::Stopped,
        Some(Planned::Unresolved(held)) => return SummaryEnd::Failed(Box::new(refused(&held))),
        Some(Planned::Routes(routes)) => routes,
    };

    let Some(first) = routes.candidates.first() else {
        return SummaryEnd::Threw("A summary had no route.".into());
    };
    let candidates = work
        .candidates
        .iter()
        .enumerate()
        .map(|(at, text)| format!("{}. {text}", at + 1))
        .collect::<Vec<_>>()
        .join("\n");
    let loaded = work.skills.unwrap_or(&[]);
    let skills = loaded
        .iter()
        .map(|skill| format!("`{skill}`"))
        .collect::<Vec<_>>()
        .join(", ");
    let tag = on_behalf_of(&d.tag, "summary");
    // One piece's question. Empty `turns` leaves its slot empty.
    let question_of = |max_chars: usize, summary: &str, turns: &str, last: bool| {
        let restores = last && !candidates.is_empty();
        let keeps = last && !skills.is_empty();
        let mut system = vec![PromptSection {
            title: "Summary".to_owned(),
            body: summary_system(&max_chars.to_string()),
        }];
        if restores {
            system.push(PromptSection {
                title: "Restore".to_owned(),
                body: SUMMARY_RESTORE.to_owned(),
            });
        }
        if keeps {
            system.push(PromptSection {
                title: "Skills".to_owned(),
                body: summary_skills(&skills),
            });
        }
        let offered = if last { candidates.as_str() } else { "" };
        Question {
            model: model.clone(),
            effort: work.model.effort,
            use_: COMPACTION.clone(),
            tag: tag.clone(),
            system,
            engine: false,
            mode: None,
            pinned: None,
            text: summary_input(or_none(summary), turns, or_none(offered)),
            tools: None,
            step_cap: None,
            run_id: None,
            slots: None,
            answer: Some(answer_of(restores, keeps)),
            deadline_ms: None,
            signal: Some(d.signal.clone()),
            ready: d.ready.clone(),
            live: d.live.clone(),
        }
    };
    // The turns a piece may hold on a route, beside its summary.
    let room_of = |view: &SizedView, max_chars: usize, summary: &str, last: bool| {
        let parts = question_parts(&question_of(max_chars, summary, "", last));
        d.sizer.room(Some(view), parts.parts())
    };

    let previous = work.previous.unwrap_or_default();
    let turns = trim_text(&turns_text(work.runs, work.elided)).to_owned();
    let turns_length = text_length(&turns);
    // A route counts when a piece beside the longest summary outgrows the summary it asks for, or holds every turn, and holds an empty slot.
    let counted: Vec<(SizedView, usize)> = engine
        .begin()
        .sizing(&routes.candidates)
        .into_iter()
        .map(|route| {
            let view = SizedView::from(&route.view);
            let output_tokens = limit_of(Some(&view)).output_tokens;
            let cap = d.sizer.chars_of(work.summary_tokens.min(output_tokens)) as usize;
            (view, cap)
        })
        .filter(|(view, cap)| {
            room_of(
                view,
                *cap,
                &padded(previous, (*cap).max(text_length(NONE))),
                true,
            ) >= (*cap).min(turns_length).max(text_length(NONE))
        })
        .collect();
    // Every counted route carries every piece, and has room for every summary.
    let Some(max_chars) = counted.iter().map(|(_, cap)| *cap).min() else {
        return SummaryEnd::Failed(Box::new(too_long_notice(first)));
    };
    let room_for = |summary: &str, last: bool| {
        counted
            .iter()
            .map(|(view, _)| room_of(view, max_chars, summary, last))
            .min()
            .unwrap_or_default()
    };

    let mut summary = previous.to_owned();
    let mut rest = turns.as_str();
    loop {
        // Every counted route holds an empty slot, so the rest runs out on a last piece.
        let last = slot_length(rest) <= room_for(&summary, true);
        let (chunk, after) = if last {
            (rest, "")
        } else {
            chunk_at(rest, room_for(&summary, false) as f64)
        };
        rest = after;
        let question = question_of(max_chars, &summary, or_none(chunk), last);
        // A copy: the compaction model's tokenizer stays out of the run's estimate.
        let deps = AskDeps {
            sizer: Some(d.sizer),
            ..d.ask.clone()
        };
        let answered = match ask(deps, question).await {
            Ok(answered) => answered,
            Err(error) => return SummaryEnd::Threw(error),
        };
        let mut notice = None;
        for entry in &answered.thread.entries {
            if rules_of(entry).carried {
                paid.rows.push(carried_row(entry));
            } else {
                paid.spend = added(paid.spend.as_ref(), spend_of(entry).as_ref());
            }
            if let Entry::KnownEntry(KnownEntry::Notice(held)) = entry {
                notice = Some(&held.notice);
            }
        }
        let result = &answered.result;
        match (result.outcome, notice) {
            (TurnOutcome::Stopped, _) => return SummaryEnd::Stopped,
            (TurnOutcome::Failed, Some(notice)) => {
                return SummaryEnd::Failed(Box::new(notice.clone()));
            }
            (TurnOutcome::Failed, None) => {
                return SummaryEnd::Threw("A summary failed without a notice.".into());
            }
            _ => {}
        }
        let refused_text = result.last.as_deref().unwrap_or_default();
        let text = summary_in(result.answer.as_ref())
            .or_else(|| summary_in(parse_json(unfenced(refused_text)).as_ref()))
            .unwrap_or_else(|| refused_text.to_owned());
        if trim_text(&text).is_empty() {
            return SummaryEnd::Empty;
        }
        if last {
            let restore = result
                .answer
                .as_ref()
                .and_then(|answer| answer.get("restore")?.as_array());
            return SummaryEnd::Done(Made {
                text,
                restore: restore
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_f64)
                    .collect(),
                keep: kept_in(result.answer.as_ref(), loaded),
                max_chars,
            });
        }
        summary = cap_summary_to_budget(&text, max_chars);
    }
}

/// A call the engine may run again, held to its tool's schema as it is now.
fn read_of(tools: &Listed, name: &str, arguments_text: &str) -> Option<Read> {
    let tool = tools.get(name)?;
    if tool.listing.restores.is_none() && tool.listing.pinned.is_none() {
        return None;
    }
    let CheckedInput::Ok(input) = checked_input(tool, arguments_text) else {
        return None;
    };
    Some(Read {
        tool: name.to_owned(),
        shape: tool.shape.clone(),
        text: format!("{name} {}", canonical_json(&input)),
        input,
    })
}

/// Reads out of view after a compaction, each once, oldest first: every pinned one the record holds, and others it takes out now.
fn lost_reads(thread: &Thread, plan: &Rotation, restored: &[HistoryRead], tools: &Listed) -> Lost {
    let elided: HashSet<String> = plan.elide.iter().cloned().collect();
    let whole: HashSet<String> = visible_files_of(&plan.keep, &elided, &[])
        .iter()
        .filter(|file| file.whole)
        .map(|file| file_key(file.scope.as_deref(), &file.file))
        .collect();
    let mut kept: HashSet<String> = HashSet::new();
    for step in plan.keep.iter().flat_map(|run| &run.steps) {
        for call in calls_of(step) {
            if call.is_error || elided.contains(&call_key(&step.id, call.index)) {
                continue;
            }
            if let Some(read) = read_of(tools, &call.tool, &call.arguments) {
                kept.insert(read.text);
            }
            if let Some(CallEffect::Resource(resource)) = &call.effect {
                kept.insert(resource.key.clone());
            }
        }
    }
    let pinned = |name: &str| {
        tools
            .get(name)
            .is_some_and(|tool| tool.listing.pinned.is_some())
    };
    let mut lost = Lost {
        pinned: Vec::new(),
        others: Vec::new(),
    };
    let mut found: HashSet<String> = HashSet::new();
    let mut add = |tool: &str, arguments: &str, effect: Option<&CallEffect>| {
        let in_view = match effect {
            Some(CallEffect::Read(read)) => {
                whole.contains(&file_key(read.scope.as_deref(), &read.file))
            }
            Some(CallEffect::Resource(resource)) => kept.contains(&resource.key),
            _ => false,
        };
        if in_view {
            return;
        }
        let Some(read) = read_of(tools, tool, arguments) else {
            return;
        };
        if kept.contains(&read.text) || !found.insert(read.text.clone()) {
            return;
        }
        if pinned(tool) {
            lost.pinned.push(read);
        } else {
            lost.others.push(read);
        }
    };
    // A pinned read one compaction missed is still in the record.
    for entry in known_entries(thread) {
        let KnownEntry::Step(step) = entry else {
            continue;
        };
        for call in step_calls(step) {
            let good = call.result.as_ref().is_some_and(|result| !result.is_error);
            if good && pinned(&call.tool) {
                add(&call.tool, &call.arguments, call.effect.as_ref());
            }
        }
    }
    for read in restored.iter().filter(|read| !read.is_error) {
        add(&read.tool, &read.arguments, read.effect.as_ref());
    }
    for step in plan.summarize.iter().flat_map(|run| &run.steps) {
        for call in calls_of(step).filter(|call| !call.is_error) {
            add(&call.tool, &call.arguments, call.effect.as_ref());
        }
    }
    lost
}

/// Runs the reads in order until the run stops or the host fails. The first `pinned` are each cut to their share.
async fn restored_reads<'a>(
    p: &RunPort,
    summary_id: &str,
    reads: &[&'a Read],
    pinned: usize,
    restore_tokens: f64,
    // What stays in view. It decides what a host's read answers.
    seen: &[VisibleFile],
) -> Result<Restored<'a>, ConversationError> {
    let sizer = p.sizer();
    let mut made = Restored {
        restored: Vec::new(),
        left: Vec::new(),
        failure: None,
    };
    if !reads.is_empty() {
        let told = asked(p, || p.host().seen(p.run_id(), seen)).await;
        if let Err(error) = told.and_then(Option::transpose) {
            made.left = reads.to_vec();
            made.failure = Some(error);
            return Ok(made);
        }
    }
    for (index, read) in reads.iter().enumerate() {
        let id = call_key(summary_id, index as u64);
        let arguments = canonical_json(&read.input);
        // A pinned read gets its share of the budget; a picked one, what the budget has left. Each less its own call.
        let share = if index < pinned {
            sizer.chars_of((restore_tokens * PINNED_SHARE).floor())
        } else {
            sizer.chars_of(restore_tokens) - history_chars(&read_turns(&made.restored)) as f64
        };
        let room = (share - text_length(&read.tool) as f64 - text_length(&arguments) as f64)
            .max(0.0) as u64;
        let mut sent = false;
        let came = asked(p, || {
            sent = true;
            let call = ToolCall {
                id: id.clone(),
                run_id: p.run_id().to_owned(),
                step_id: summary_id.to_owned(),
                index: index as u64,
                tool: read.tool.clone(),
                input: read.input.clone(),
                restores: Some(()),
                room: Some(room),
                shape: Some(read.shape.clone()),
            };
            p.host().call(&call, p.signal())
        })
        .await;
        let answer = match came.and_then(Option::transpose) {
            Ok(Some(answer)) => answer,
            Ok(None) => {
                if sent {
                    p.tell(LiveFrame::ToolCancelled(LiveFrameToolCancelled { id }))
                        .await?;
                }
                made.left.extend(&reads[index..]);
                return Ok(made);
            }
            Err(error) => {
                made.left.extend(&reads[index..]);
                made.failure = Some(error);
                return Ok(made);
            }
        };
        let (answer, shown) = if index < pinned {
            cut_answer(answer, room as usize)
        } else {
            (answer, 1)
        };
        made.restored.push(HistoryRead {
            id: id.clone(),
            call_id: id,
            tool: read.tool.clone(),
            arguments,
            text: answer.result.text,
            is_error: answer.result.is_error,
            effect: answer.effect,
        });
        let chars = history_chars(&read_turns(&made.restored));
        if sizer.estimate(chars as f64) > restore_tokens || shown == 0 {
            made.restored.pop();
            made.left.push(read);
        }
    }
    Ok(made)
}

/// Kept steps whose thoughts stood on what is gone.
fn kept_thoughts(keep: &[HistoryRun]) -> Vec<CoveredStep> {
    let thinks = |step: &&HistoryStep| {
        step.thoughts_retired.is_none()
            && step
                .parts
                .iter()
                .any(|part| matches!(part, HistoryPart::Thought(_)))
    };
    keep.iter()
        .flat_map(|run| {
            run.steps.iter().filter(thinks).map(|step| CoveredStep {
                run_id: run.run_id.clone(),
                step_id: step.id.clone(),
            })
        })
        .collect()
}

/// The loaded skills that stay when a summary names none: the newest that fit `room`.
fn fitting_skills(loaded: &[PinnedItem], room: f64) -> Vec<String> {
    let mut over = loaded
        .iter()
        .map(|item| text_length(&pinned_text(item)) as f64)
        .sum::<f64>()
        - room;
    let mut kept = Vec::new();
    for item in loaded {
        if over <= 0.0 {
            if let Some(skill) = &item.skill {
                kept.push(skill.clone());
            }
        } else {
            over -= text_length(&pinned_text(item)) as f64;
        }
    }
    kept
}

/// What a summary cost when no summary lands.
fn spent_row(d: &AskDeps, model: &str, spend: Spend) -> ThreadEventUsage {
    ThreadEventUsage {
        id: d.ids.new_id(),
        run_id: None,
        at: d.scheduler.now_ms() as f64,
        tokens: spend.tokens,
        cost: spend.cost,
        model: Some(model.to_owned()),
        finish: None,
        provider: None,
        generation: None,
        purpose: Some(ThreadEventUsagePurpose::Summary),
    }
}

fn rotation(p: &RunPort, covers: Coverage, head: Option<&String>) -> ThreadEvent {
    ThreadEvent::Rotation(ThreadEventRotation {
        id: p.new_id(),
        run_id: p.run_id().to_owned(),
        at: p.now(),
        covers,
        after: head.cloned(),
    })
}

/// Covers it with no summary.
async fn dropped(
    p: &RunPort,
    covers: Coverage,
    head: Option<&String>,
) -> Result<Option<RunEnded>, ConversationError> {
    p.land(rotation(p, covers, head)).await?;
    p.land(ThreadEvent::Notice(ThreadEventNotice {
        id: p.new_id(),
        run_id: p.run_id().to_owned(),
        at: p.now(),
        notice: empty_notice(NoticeKind::HistoryDropped),
    }))
    .await?;
    Ok(None)
}

/// Covers what the plan removes, with a summary and the reads still needed. Answers how the run ended, if it did.
async fn compact(
    p: &RunPort,
    history: &History,
    plan: &Rotation,
    covers: Coverage,
    budget: &Budget,
    tools: &Listed,
) -> Result<Option<RunEnded>, ConversationError> {
    let head = history.head.as_ref();
    let run_id = || Some(p.run_id().to_owned());
    let model = match asked(p, || p.host().compactor()).await? {
        None => return Ok(Some(STOPPED)),
        Some(chosen) => chosen?,
    };
    let Some(model) = model else {
        return dropped(p, covers, head).await;
    };

    let elided: HashSet<String> = plan.elide.iter().cloned().collect();
    let lost = lost_reads(&p.thread(), plan, &history.restored, tools);
    let loaded = p.skills();
    let skill_names: Vec<String> = loaded
        .iter()
        .filter_map(|item| item.skill.clone())
        .collect();
    let deps = p.summary_deps();
    let ask = deps.ask.clone();
    let summarizing = p
        .quiet(|| {
            let work = SummaryWork {
                model: &model,
                previous: history.summary.as_ref().map(|held| held.text.as_str()),
                runs: &plan.summarize,
                elided: &elided,
                candidates: lost.others.iter().map(|read| read.text.as_str()).collect(),
                summary_tokens: budget.summary_tokens,
                skills: Some(&skill_names),
            };
            summarized(deps, work)
        })
        .await?;
    let (paid, end) = p.alongside(summarizing).await;
    for row in paid.rows {
        let landed = match row {
            Row::Usage(held) => ThreadEvent::Usage(ThreadEventUsage {
                run_id: run_id(),
                ..held
            }),
            Row::Skipped(held) => ThreadEvent::Skipped(ThreadEventSkipped {
                run_id: p.run_id().to_owned(),
                ..held
            }),
        };
        p.land(landed).await?;
    }
    let made = match end {
        SummaryEnd::Done(made) => made,
        end => {
            if let Some(spend) = paid.spend {
                p.land(ThreadEvent::Usage(ThreadEventUsage {
                    run_id: run_id(),
                    ..spent_row(&ask, &model.model, spend)
                }))
                .await?;
            }
            return match end {
                SummaryEnd::Stopped => Ok(Some(STOPPED)),
                SummaryEnd::Threw(error) => Err(error),
                SummaryEnd::Failed(notice) => ended_as(p, Ended::Notice(*notice)).await.map(Some),
                _ => dropped(p, covers, head).await,
            };
        }
    };

    let mut picked = HashSet::new();
    let picks = made.restore.iter().filter_map(|number| {
        let at = *number as usize;
        let read = lost.others.get(at.checked_sub(1)?)?;
        picked.insert(at).then_some(read)
    });
    let reads: Vec<&Read> = lost.pinned.iter().chain(picks).collect();
    let summary_id = p.new_id();
    let Restored {
        restored,
        left,
        failure,
    } = restored_reads(
        p,
        &summary_id,
        &reads,
        lost.pinned.len(),
        budget.restore_tokens.unwrap_or(0.0),
        &visible_files_of(&plan.keep, &elided, &[]),
    )
    .await?;
    let note_room = (made.max_chars as f64 * OMITTED_SHARE).floor() as usize;
    let kept: HashSet<String> = made
        .keep
        .clone()
        .unwrap_or_else(|| {
            fitting_skills(
                &loaded,
                p.sizer()
                    .chars_of((budget.pool_tokens * SKILLS_SHARE).floor()),
            )
        })
        .into_iter()
        .collect();
    let (stay, gone): (Vec<String>, Vec<String>) = loaded
        .iter()
        .filter_map(|item| item.skill.clone())
        .partition(|skill| kept.contains(skill));
    let mut omitted = String::new();
    if !left.is_empty() {
        let named: Vec<&str> = left.iter().map(|read| read.text.as_str()).collect();
        omitted.push_str(&format!(
            "\n\n{}",
            head_of(&not_restored(&named.join("; ")), note_room)
        ));
    }
    // A skill that leaves is not named.
    if !stay.is_empty() {
        let skills = stay
            .iter()
            .map(|skill| format!("`{skill}`"))
            .collect::<Vec<_>>()
            .join(", ");
        omitted.push_str(&format!(
            "\n\n{}",
            head_of(&skills_current(&skills), note_room)
        ));
    }
    let room = made.max_chars.saturating_sub(text_length(&omitted));
    let spend = paid.spend.unwrap_or(Spend {
        tokens: None,
        cost: None,
    });
    p.land(ThreadEvent::Summary(ThreadEventSummary {
        id: summary_id,
        run_id: run_id(),
        at: p.now(),
        text: cap_summary_to_budget(&made.text, room) + &omitted,
        covers,
        after: head.cloned(),
        tokens: spend.tokens,
        cost: spend.cost,
        dropped: if gone.is_empty() {
            None
        } else {
            Some(gone.clone())
        },
        restored: restored
            .into_iter()
            .map(|read| RestoredRead {
                id: read.id,
                call_id: read.call_id,
                tool: read.tool,
                arguments: read.arguments,
                text: read.text,
                is_error: read.is_error,
                effect: read.effect,
            })
            .collect(),
        retired: kept_thoughts(&plan.keep),
    }))
    .await?;
    if !gone.is_empty() {
        p.drop(&gone);
    }
    // The summary is paid for; it stands.
    match failure {
        Some(error) => Err(error),
        None => Ok(None),
    }
}

/// The history the next step sends, after a rotation or a compaction when it outgrew its pool.
pub async fn fitted_history(
    p: &RunPort,
    run: &RunRoute,
    candidates: &[Resolved],
    tools: &Listed,
    // The system prompt, the tool list and the answer schema.
    fixed: &Measured,
    // Apply cold-point reminder shedding.
    cold: bool,
) -> Result<Fitted, ConversationError> {
    let sizer = p.sizer();
    let history = p.quiet(|| history_of(&p.thread(), cold)).await?;
    let sized: Vec<SizedView> = run
        .sizing(candidates)
        .into_iter()
        .map(|route| SizedView::from(&route.view))
        .collect();
    // A window the top alone overflows sizes nothing; the request check leaves its route out.
    let fits: Vec<&SizedView> = sized
        .iter()
        .filter(|view| sizer.fits(Some(view), fixed))
        .collect();
    // No history fits where the top alone does not: end before paying to shrink it.
    if let (true, Some(first)) = (fits.is_empty(), candidates.first()) {
        return Ok(Fitted::Ended(ended_as(p, too_long(first)).await?));
    }
    let sizing = if fits.is_empty() {
        sized.iter().collect()
    } else {
        fits
    };
    let view = tightest(&sizing).map(|at| sizing[at].clone());
    let budget = budget_of(view.as_ref());
    let floating_chars = sizer.chars_of(floating_tokens_of(&budget));
    let fixed = fixed.chars as f64 - sizer.chars_of(fixed_tokens_of(view.as_ref()));
    let summary = history
        .summary
        .as_ref()
        .filter(|held| !held.text.is_empty())
        .map_or(0, |held| text_length(&history_summary(&held.text)));
    let carried = (summary + history_chars(&read_turns(&history.restored))) as f64
        + 0f64.max(fixed)
        + floating_chars;
    let floating_chars = floating_chars as usize;
    let plan = plan_rotation(
        &history.runs,
        &budget,
        &sizer,
        p.run_id(),
        &history.covers.elided,
        carried,
    );
    let next = merge_coverage(
        &history.covers,
        PlanCover::from(&plan),
        &history.runs,
        p.run_id(),
    );
    if same_coverage(&history.covers, &next) {
        return Ok(Fitted::History {
            history: Box::new(history),
            floating_chars,
        });
    }
    if plan.summarize.is_empty() {
        p.land(rotation(p, next, history.head.as_ref())).await?;
    } else if let Some(over) = compact(p, &history, &plan, next, &budget, tools).await? {
        return Ok(Fitted::Ended(over));
    }
    let history = p.quiet(|| history_of(&p.thread(), cold)).await?;
    Ok(Fitted::History {
        history: Box::new(history),
        floating_chars,
    })
}

/// What a model was sent up to the end of this run: the summary standing then, and the runs since.
fn history_through(thread: &Thread, through: &str) -> Result<History, ConversationError> {
    let last = placed_entries(thread)
        .into_iter()
        .rfind(|entry| entry_run(entry) == Some(through) && !rules_of(entry).trails);
    last.and_then(|last| {
        let init = BranchInit {
            id: &thread.id,
            now: thread.created_at,
        };
        branch_of(thread, entry_id(last).unwrap_or_default(), init)
    })
    .map(|above| history_of(&above, false))
    .ok_or_else(|| format!("The record holds no row of run {through}.").into())
}

/// A summary of everything above this row's run, or why there is none. `rows` are to be stored either way.
pub async fn summary_through(d: SummaryDeps, work: ThroughWork<'_>) -> Through {
    let mut rows = Vec::new();
    let end = match through_end(d, work, &mut rows).await {
        Ok(end) => end,
        Err(error) => ThroughEnd::Threw(error),
    };
    Through { rows, end }
}

async fn through_end(
    d: SummaryDeps,
    work: ThroughWork<'_>,
    rows: &mut Vec<ThreadEventUsage>,
) -> Result<ThroughEnd, ConversationError> {
    let refuse = |refusal: ConversationRefusal| Ok(ThroughEnd::Refused(Box::new(refusal.into())));
    let Some(covers) = runs_above(work.thread, work.row) else {
        return refuse(ConversationRefusal::Nothing);
    };
    let Some(through) = covers.last() else {
        return refuse(ConversationRefusal::Nothing);
    };
    let history = history_through(work.thread, through)?;
    if history.runs.is_empty() && history.summary.is_none() {
        return refuse(ConversationRefusal::Nothing);
    }
    let model = match ended(&d.signal, || work.host.compactor()).await {
        None => return refuse(ConversationRefusal::Stopped),
        Some(chosen) => chosen?,
    };
    let Some(model) = model else {
        return refuse(ConversationRefusal::NoModel);
    };
    let planned = match &work.thread.model {
        Some(held) => ended(&d.signal, || d.ask.engine.routes(held, work.use_)).await,
        None => None,
    };
    let view = match &planned {
        Some(Planned::Routes(routes)) => tightest_of(&d.ask.engine.begin(), &routes.candidates),
        _ => None,
    };

    let (ask, signal) = (d.ask.clone(), d.signal.clone());
    let summary = SummaryWork {
        model: &model,
        previous: history.summary.as_ref().map(|held| held.text.as_str()),
        runs: &history.runs,
        elided: &history.covers.elided.iter().cloned().collect(),
        candidates: Vec::new(),
        summary_tokens: budget_of(view.as_ref()).summary_tokens,
        skills: None,
    };
    let (paid, end) = summarized(d, summary).await;
    rows.extend(paid.rows.into_iter().filter_map(|row| match row {
        Row::Usage(held) => Some(held),
        Row::Skipped(_) => None,
    }));
    let stopped = signal.is_cancelled();
    if let SummaryEnd::Done(made) = &end {
        return Ok(ThroughEnd::Done {
            covers,
            text: cap_summary_to_budget(&made.text, made.max_chars),
            spend: paid.spend.unwrap_or(Spend {
                tokens: None,
                cost: None,
            }),
        });
    }
    if let Some(spend) = paid.spend {
        rows.push(spent_row(&ask, &model.model, spend));
    }
    let notice = match end {
        SummaryEnd::Threw(error) => return Err(error),
        SummaryEnd::Stopped => return refuse(ConversationRefusal::Stopped),
        _ if stopped => return refuse(ConversationRefusal::Stopped),
        SummaryEnd::Failed(notice) => Some(*notice),
        _ => None,
    };
    Ok(ThroughEnd::Refused(Box::new(Refused {
        refusal: ConversationRefusal::Failed,
        notice,
    })))
}
