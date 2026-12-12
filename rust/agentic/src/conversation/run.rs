//! One run of a conversation: request, step, calls, until an answer with nothing left to do.

use std::collections::HashSet;
use std::future::poll_fn;
use std::pin::pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Value, stringify_json};
use nyaaai_contract::reminder::{capped_reminder_blocks, mode_block};
use nyaaai_contract::shapes::conversation::{
    LiveFrame, LiveFrameAttemptReset, LiveFrameHeld, LiveFrameReleased, LiveFrameRetry,
    LiveFrameStepSnapshot, LiveFrameStepStarted, LiveFrameToolCancelled, ToolAnswer,
    ToolAnswerResult, ToolCall,
};
use nyaaai_contract::shapes::health::{ErrorStatus, GateWaiting};
use nyaaai_contract::shapes::provider::{NoticeKind, Skip};
use nyaaai_contract::shapes::step::{
    CanonicalRequest, CanonicalRequestCache, CanonicalRequestCacheKind, CanonicalRequestSchema,
    Effort, FailureBilled, FailureCategory, FinishReason, NormalizedUsage, ReplyPart,
    ReplyPartCall, StepResult, ToolSpec, Turn, TurnPart,
};
use nyaaai_contract::shapes::thread::{
    CallStatus, KnownEntry, StepPart, StepProducer, StepTokens, StoredCall, Thread, ThreadRun,
    TurnOutcome,
};
use nyaaai_contract::shapes::thread_event::{
    ThreadEvent, ThreadEventFrontSent, ThreadEventSkipped, ThreadEventStepEnded,
    ThreadEventToolResult, ThreadEventToolResultError, ThreadEventToolResultResult,
    ThreadEventUsage, ThreadEventUsagePurpose,
};
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::text::{text_length, trim_text};

use super::answer::{answer_schema, checked_answer};
use super::budget::{PromptParts, SizedView, budget_of, limit_of};
use super::catalog::{
    Drift, drift_of, drift_reminder, drifted, reload_answer, search_answer, stale_refusal,
};
use super::compaction::{Fitted, fitted_history, tightest_of};
use super::conversation::{ConversationError, RunPort, Waiter};
use super::front::{
    ColdInput, ColdReason, Front, cache_lifetime_ms, cold_reason, fixed_fingerprint,
    front_fingerprint, front_record, history_shape,
};
use super::port::{Held, NOTHING, RunEnded, STOPPED, asked, ended_as, refused};
use super::results::{cut_answer, shared_rooms, step_share_of};
use super::tools::{
    CheckedInput, Listed, answers_itself, checked_input, parsed_input, unknown_answer,
};
use crate::failure::{FailureExtra, failed, failure_of};
use crate::lifecycle::lifecycle::{
    Attempt, Call, CallEnd, Ended, Metered, Observer, RunRoute, SendError, metered_of, notice,
    too_long,
};
use crate::models::view::run_effort;
use crate::prompts::{NOT_RUN, PARKED_RESULT, answer_correction, history_summary};
use crate::provider::resolver::{Planned, Resolved, Routes};
use crate::step::{StepAssembler, final_text, reply_calls, reply_text};
use crate::thread::effects::visible_files_of;
use crate::thread::entries::{call_key, known_entries, run_of};
use crate::thread::fold::{history_of, read_turns, turns_of};
use crate::transport::{EventStream, TransportError};
use crate::usage::cost::{step_cost, wants_long_cache};

////////////////////////////////
//  Interfaces & Types

/// What every request of one step shares.
struct Shared {
    system: Vec<String>,
    summary: Option<String>,
    history: Vec<Turn>,
    state: Option<String>,
    tools: Option<Vec<ToolSpec>>,
    schema: Option<CanonicalRequestSchema>,
    session: String,
    /// Read once, at the run's start.
    effort: Option<Effort>,
}

/// One step's attempts: the assembler of the latest, and its number, counted across a refit.
struct StepState {
    assembler: Mutex<StepAssembler>,
    attempt: AtomicU64,
}

impl StepState {
    fn new() -> Self {
        Self {
            assembler: Mutex::new(StepAssembler::new()),
            attempt: AtomicU64::new(0),
        }
    }

    fn assembler(&self) -> MutexGuard<'_, StepAssembler> {
        assembler_of(&self.assembler)
    }
}

/// A step a host refused as too long: fitted again under its own id.
struct Refit {
    step_id: String,
    state: Arc<StepState>,
    /// The refused request's size.
    chars: usize,
    entry: String,
}

////////////////////////////////
//  Constants

/// Corrections one run may ask for.
const MAX_CORRECTIONS: u32 = 2;

/// Separates notice and reminders.
const STATE_GAP: &str = "\n\n";

////////////////////////////////
//  Functions & Helpers

fn assembler_of(mutex: &Mutex<StepAssembler>) -> MutexGuard<'_, StepAssembler> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Step rows a run holds.
pub fn steps_of(thread: &Thread, run_id: &str) -> usize {
    known_entries(thread)
        .filter(|entry| matches!(entry, KnownEntry::Step(step) if step.run_id == run_id))
        .count()
}

fn producer_of(route: &Resolved, host: Option<&str>) -> StepProducer {
    StepProducer {
        entry: route.entry.id.clone(),
        label: route.entry.label.clone(),
        kind: route.kind.kind(),
        plan: route.entry.plan,
        model: route.binding.id.clone(),
        host: host.map(str::to_owned),
    }
}

fn stored_parts(parts: &[ReplyPart]) -> Vec<StepPart> {
    parts
        .iter()
        .map(|part| match part {
            ReplyPart::Call(call) => StepPart::Call(StoredCall {
                index: call.index as u64,
                wire_id: (!call.wire_id.is_empty()).then(|| call.wire_id.clone()),
                tool: call.name.clone(),
                arguments: call.arguments_text.clone(),
                status: None,
                effect: None,
                error: None,
                result: None,
                slots: None,
            }),
            ReplyPart::Text(text) => StepPart::Text(text.clone()),
            ReplyPart::Thought(thought) => StepPart::Thought(thought.clone()),
        })
        .collect()
}

fn tokens_of(usage: Option<&NormalizedUsage>) -> Option<StepTokens> {
    usage.map(|usage| StepTokens {
        input: usage.input,
        output: usage.output,
        cached: usage.cached,
    })
}

fn carries_thoughts(history: &[Turn]) -> bool {
    history.iter().any(|turn| match turn {
        Turn::Step(step) => step
            .parts
            .iter()
            .any(|part| matches!(part, TurnPart::Thought(_))),
        Turn::User(_) => false,
    })
}

fn effort_of(run: &ThreadRun) -> Option<Effort> {
    run.effort.as_deref().and_then(Effort::parse)
}

fn long_cache(tag: &CallTag, route: &Resolved) -> bool {
    wants_long_cache(tag, route.view.cache_write1h.is_some())
}

fn cache_of(p: &RunPort, route: &Resolved) -> CanonicalRequestCache {
    let view = &route.view;
    let cached = p.options().uncached.is_none();
    let cache = view.cache.unwrap_or(view.row.cache);
    CanonicalRequestCache {
        kind: CanonicalRequestCacheKind::parse(cache.as_str())
            .filter(|_| cached)
            .unwrap_or(CanonicalRequestCacheKind::None),
        ttl: (cached && long_cache(&p.options().tag, route)).then_some(()),
    }
}

/// Model, route, cache, and answer schema.
struct Fixed {
    fingerprint: String,
    lifetime_ms: u64,
}

/// A fitted rotation starts a cold point.
async fn fronted_history(
    p: &RunPort,
    run: &RunRoute,
    candidates: &[Resolved],
    fixed: &Fixed,
    schema: Option<&CanonicalRequestSchema>,
) -> Result<(Arc<Front>, Fitted), ConversationError> {
    let fixed_of = |front: &Front| {
        p.sizer().measure(PromptParts {
            system: &front.system,
            summary: None,
            history: &[],
            state: None,
            tools: Some(&front.tools),
            schema: schema.map(|held| &held.json),
        })
    };
    let (record, shape) = p
        .quiet(|| {
            let thread = p.thread();
            (front_record(&thread), history_shape(&thread, None))
        })
        .await?;
    let held = p.held_front();
    let live = p.live_front();
    let held_hash = held
        .as_ref()
        .map(|front| front_fingerprint(front, &fixed.fingerprint));
    let live_hash = front_fingerprint(&live, &fixed.fingerprint);
    let reloaded = p.reloading();
    let mut cold = cold_reason(ColdInput {
        standing: record.standing.as_ref(),
        rewritten: record.rewritten,
        last_step_at: record.last_step_at,
        now: p.now() as u64,
        fixed: &fixed.fingerprint,
        held: held_hash.as_deref(),
        live: &live_hash,
        reload: reloaded.is_some(),
    });
    let standing = record.standing.as_ref().map(|front| front.hash.as_str());
    let mut front = match held {
        Some(held) if cold.is_none() && held_hash.as_deref() == standing => held,
        _ => Arc::clone(&live),
    };
    let shed = cold.is_some();
    let mut fitted =
        fitted_history(p, run, candidates, &front.listed, &fixed_of(&front), shed).await?;
    if matches!(fitted, Fitted::Ended(_)) {
        return Ok((front, fitted));
    }
    if p.quiet(|| history_shape(&p.thread(), None)).await? != shape {
        // A compaction may have dropped skills from the top.
        front = p.live_front();
        if cold.is_none() {
            cold = Some(ColdReason::Rewritten);
            fitted =
                fitted_history(p, run, candidates, &front.listed, &fixed_of(&front), true).await?;
            if matches!(fitted, Fitted::Ended(_)) {
                return Ok((front, fitted));
            }
        }
    }
    p.hold_front(Arc::clone(&front), reloaded);
    if cold.is_some() {
        let history = p.quiet(|| history_shape(&p.thread(), None)).await?;
        p.land(ThreadEvent::FrontSent(ThreadEventFrontSent {
            id: p.new_id(),
            run_id: p.run_id().to_owned(),
            at: p.now(),
            front: front_fingerprint(&front, &fixed.fingerprint),
            fixed: fixed.fingerprint.clone(),
            history,
            lifetime_ms: fixed.lifetime_ms as f64,
        }))
        .await?;
    }
    Ok((front, fitted))
}

fn request_of(p: &RunPort, shared: &Shared, route: &Resolved) -> CanonicalRequest {
    let view = &route.view;
    let effort = run_effort(Some(view), shared.effort);
    CanonicalRequest {
        model: route.binding.id.clone(),
        system: shared.system.clone(),
        summary: shared.summary.clone(),
        history: shared.history.clone(),
        state: shared.state.clone(),
        tools: shared.tools.clone(),
        tool_choice: None,
        schema: shared.schema.clone(),
        effort,
        cache: cache_of(p, route),
        // The reserve the check held back.
        max_tokens: Some(limit_of(Some(&SizedView::from(view))).output_tokens as i64),
        session: shared.session.clone(),
        zdr_only: route.zdr_only(),
    }
}

fn send_error(error: TransportError) -> SendError {
    match error {
        TransportError::Provider(held) => Box::new(held),
        TransportError::Cancelled => Box::new(TransportError::Cancelled),
    }
}

/// A billed request that failed, as a usage row.
async fn land_failed(
    p: &RunPort,
    id: String,
    route: &Resolved,
    error: &SendError,
    billed: Option<FailureBilled>,
) -> Result<(), ConversationError> {
    let owed = failure_of(&**error).and_then(|held| held.billed.clone());
    let usage = billed
        .as_ref()
        .and_then(|held| held.usage.clone())
        .or_else(|| owed.as_ref().and_then(|held| held.usage.clone()));
    let pick = |from: fn(&FailureBilled) -> Option<String>| {
        billed
            .as_ref()
            .and_then(from)
            .or_else(|| owed.as_ref().and_then(from))
    };
    let generation = pick(|held| held.generation_id.clone());
    if usage.is_none() && generation.is_none() {
        return Ok(());
    }
    p.land(ThreadEvent::Usage(ThreadEventUsage {
        id,
        run_id: Some(p.run_id().to_owned()),
        at: p.now(),
        tokens: tokens_of(usage.as_ref()),
        cost: Some(step_cost(
            usage.as_ref(),
            route.view.price.as_ref(),
            long_cache(&p.options().tag, route),
        )),
        model: Some(route.key.clone()),
        finish: None,
        provider: pick(|held| held.host.clone()),
        generation,
        purpose: Some(ThreadEventUsagePurpose::Failed),
    }))
    .await
}

/// One step's request, sent through a route.
struct StepCall<'s> {
    p: &'s RunPort,
    step_id: &'s str,
    shared: &'s Shared,
    state: Arc<StepState>,
}

impl StepCall<'_> {
    /// One attempt's stream, assembled.
    async fn stream(
        &self,
        route: &Resolved,
        first_token: &(dyn Fn() + Send + Sync),
        attempt: u64,
    ) -> Result<StepResult, SendError> {
        let p = self.p;
        let producer = producer_of(route, None);
        let mut events: Option<EventStream<'_>> = None;
        loop {
            // The first pull starts the request.
            let pulled = asked(p, || {
                let held = events.get_or_insert_with(|| {
                    route.transport.stream(
                        &*route.codec,
                        request_of(p, self.shared, route),
                        p.signal(),
                    )
                });
                Box::pin(held.next())
            })
            .await
            .map_err(|error| error as SendError)?;
            // A stopped stream is let go, as the transport does.
            let Some(pulled) = pulled else {
                return Err(send_error(TransportError::Cancelled));
            };
            let event = match pulled {
                Ok(Some(event)) => event,
                Ok(None) => break,
                Err(error) => return Err(send_error(error)),
            };
            let (parts, seen) = {
                let mut assembler = self.state.assembler();
                let changed = assembler
                    .add(&event)
                    .map_err(|error| Box::new(error) as SendError)?;
                (
                    changed.then(|| stored_parts(&assembler.snapshot())),
                    assembler.output_seen(),
                )
            };
            if let Some(parts) = parts {
                p.tell(LiveFrame::StepSnapshot(LiveFrameStepSnapshot {
                    run_id: p.run_id().to_owned(),
                    step_id: self.step_id.to_owned(),
                    attempt,
                    producer: producer.clone(),
                    parts,
                }))
                .await
                .map_err(|error| error as SendError)?;
            }
            if seen {
                first_token();
            }
        }
        let result = self.state.assembler().result();
        if result.finish == FinishReason::Error {
            return Err(Box::new(failed(
                FailureCategory::Stream,
                "The provider ended the step.",
                FailureExtra::default(),
            )));
        }
        let cut = matches!(
            result.finish,
            FinishReason::Length | FinishReason::ContentFilter
        );
        if !cut && trim_text(&reply_text(&result)).is_empty() && reply_calls(&result).is_empty() {
            return Err(Box::new(failed(
                FailureCategory::Empty,
                "The reply was empty.",
                FailureExtra::default(),
            )));
        }
        Ok(result)
    }
}

impl Call for StepCall<'_> {
    type Value = StepResult;

    fn tag(&self) -> &CallTag {
        &self.p.options().tag
    }

    fn cancel(&self) -> &CancelToken {
        self.p.signal()
    }

    fn ended(&self) -> Option<CallEnd> {
        self.p.ended()
    }

    fn send<'a>(
        &'a self,
        route: &'a Resolved,
        first_token: &'a (dyn Fn() + Send + Sync),
    ) -> BoxFuture<'a, Result<StepResult, SendError>> {
        Box::pin(async move {
            *self.state.assembler() = StepAssembler::new();
            let attempt = self.state.attempt.fetch_add(1, Ordering::SeqCst) + 1;
            let error = match self.stream(route, first_token, attempt).await {
                Ok(result) => return Ok(result),
                Err(error) => error,
            };
            let p = self.p;
            let billed = self.state.assembler().billed();
            land_failed(
                p,
                format!("{}/{attempt}", self.step_id),
                route,
                &error,
                billed,
            )
            .await
            .map_err(|failed| failed as SendError)?;
            // A failed attempt's partial output is void.
            let reset = p
                .quiet(|| self.state.assembler().output_seen() && !p.signal().is_cancelled())
                .await
                .map_err(|failed| failed as SendError)?;
            if reset {
                p.tell(LiveFrame::AttemptReset(LiveFrameAttemptReset {
                    run_id: p.run_id().to_owned(),
                    step_id: self.step_id.to_owned(),
                    attempt,
                }))
                .await
                .map_err(|failed| failed as SendError)?;
            }
            Err(error)
        })
    }

    fn read(&self, value: &StepResult) -> Metered {
        metered_of(value)
    }

    fn usage(value: &StepResult) -> Option<&NormalizedUsage> {
        value.usage.as_ref()
    }

    fn billed(&self) -> Option<FailureBilled> {
        self.state.assembler().billed()
    }
}

/// What the lifecycle tells of a step, shown live.
struct StepWatch {
    p: RunPort,
    step_id: String,
    state: Arc<StepState>,
}

impl Observer for StepWatch {
    fn fresh(&self) -> bool {
        !self.state.assembler().output_seen()
    }

    fn on_retry(&self, attempt: i64, wait_ms: f64, status: &ErrorStatus) {
        // Shown behind what came before; nothing waits for it.
        drop(self.p.tell(LiveFrame::Retry(LiveFrameRetry {
            run_id: self.p.run_id().to_owned(),
            attempt: attempt.max(0).unsigned_abs(),
            wait_ms,
            status: status.clone(),
        })));
    }

    fn on_wait(&self, waiting: Option<&GateWaiting>) {
        let run_id = self.p.run_id().to_owned();
        drop(self.p.tell(match waiting {
            None => LiveFrame::Released(LiveFrameReleased { run_id }),
            Some(waiting) => LiveFrame::Held(LiveFrameHeld {
                run_id,
                waiting: waiting.clone(),
            }),
        }));
    }

    fn on_skip(&self, skip: &Skip) {
        let attempt = self.state.attempt.load(Ordering::SeqCst);
        // Lands behind what came before; nothing waits for it.
        drop(self.p.land(ThreadEvent::Skipped(ThreadEventSkipped {
            id: format!("{}/{attempt}/{}", self.step_id, skip.entry),
            run_id: self.p.run_id().to_owned(),
            at: self.p.now(),
            step_id: Some(self.step_id.clone()),
            entry: skip.entry.clone(),
            label: skip.label.clone(),
            reason: skip.reason,
        })));
    }
}

/// One step, retried whole until an attempt has output. `state` counts attempts across a refit.
async fn stream_step<'r>(
    p: &RunPort,
    run: &RunRoute,
    step_id: &str,
    routes: &'r Routes,
    shared: &Shared,
    state: &Arc<StepState>,
) -> Result<Attempt<'r, StepResult>, ConversationError> {
    *state.assembler() = StepAssembler::new();
    let call = StepCall {
        p,
        step_id,
        shared,
        state: Arc::clone(state),
    };
    let watch: Arc<dyn Observer> = Arc::new(StepWatch {
        p: p.clone(),
        step_id: step_id.to_owned(),
        state: Arc::clone(state),
    });
    p.alongside(run.run(routes, &call, &watch)).await
}

fn tool_result(p: &RunPort, step_id: &str, index: u64, answer: ToolAnswer) -> ThreadEvent {
    ThreadEvent::ToolResult(ThreadEventToolResult {
        run_id: p.run_id().to_owned(),
        step_id: step_id.to_owned(),
        index,
        status: answer.status,
        effect: answer.effect,
        error: answer.error.map(|held| ThreadEventToolResultError {
            code: held.code,
            message: held.message,
            fix: held.fix,
        }),
        result: ThreadEventToolResultResult {
            text: answer.result.text,
            is_error: answer.result.is_error,
        },
        slots: answer.slots,
    })
}

/// How a step's calls ended.
enum CallsEnded {
    Ran,
    Stopped,
    /// What the parking call asks.
    Parked(String),
}

/// What follows a step's calls.
enum Next {
    Ended(RunEnded),
    /// The taken messages, or a correction, landing.
    Again(Waiter),
}

/// One call of a group: asked of the host, or answered by the engine.
struct Member {
    index: u64,
    /// Set once the host was asked.
    id: Option<String>,
    /// The engine's answer: a refusal, or a parking call's.
    own: Option<ToolAnswer>,
    /// What a parking call asks.
    question: Option<String>,
    /// The host's answer until it came.
    asked: Option<BoxFuture<'static, Result<ToolAnswer, ConversationError>>>,
    /// Polled at least once; one never polled never ran.
    started: bool,
    /// What came, kept stopped or not.
    came: Option<Result<ToolAnswer, ConversationError>>,
}

/// A parking call's question: its input's own, or the whole input.
fn question_of(input: &Value) -> String {
    match input.get("question").and_then(Value::as_str) {
        Some(asked) => asked.to_owned(),
        None => stringify_json(input),
    }
}

/// The engine's own answer to a call.
fn own_answer(status: CallStatus, text: &str) -> ToolAnswer {
    ToolAnswer {
        status,
        effect: None,
        result: ToolAnswerResult {
            text: text.to_owned(),
            is_error: status != CallStatus::Ok,
        },
        error: None,
        slots: None,
    }
}

/// The engine's answer to a call, with what a parking call asks.
fn owned(index: u64, own: ToolAnswer, question: Option<String>) -> Member {
    Member {
        index,
        id: None,
        own: Some(own),
        question,
        asked: None,
        started: false,
        came: None,
    }
}

/// Asks the host now with `room` characters to answer in, or holds the engine's answer. Traits are
/// read as they are now.
fn ask(
    p: &RunPort,
    step_id: &str,
    call: &ReplyPartCall,
    tools: &Listed,
    live: &Listed,
    drift: &Drift,
    room: u64,
) -> Member {
    let index = call.index as u64;
    let name = call.name.as_str();
    if let Some(stale) = stale_refusal(name, tools, live, drift) {
        return owned(index, stale, None);
    }
    let Some(tool) = tools.get(name) else {
        return owned(index, unknown_answer(name), None);
    };
    let traits = &live.get(name).unwrap_or(tool).listing;
    if answers_itself(traits) {
        let input = match checked_input(tool, &call.arguments_text) {
            CheckedInput::Ok(input) => input,
            CheckedInput::Refused(answer) => return owned(index, *answer, None),
        };
        if traits.parks.is_some() {
            let parked = own_answer(CallStatus::Ok, PARKED_RESULT);
            return owned(index, parked, Some(question_of(&input)));
        }
        if traits.searches.is_some() {
            return owned(index, search_answer(&input, tools, live, drift), None);
        }
        if drifted(drift) {
            p.reload();
        }
        return owned(index, reload_answer(drift), None);
    }
    let input = match parsed_input(tool, &call.arguments_text) {
        CheckedInput::Ok(input) => input,
        CheckedInput::Refused(answer) => return owned(index, *answer, None),
    };
    let id = call_key(step_id, index);
    let asked = ToolCall {
        id: id.clone(),
        run_id: p.run_id().to_owned(),
        step_id: step_id.to_owned(),
        index,
        tool: call.name.clone(),
        input,
        restores: None,
        room: Some(room),
        shape: Some(tool.shape.clone()),
    };
    Member {
        index,
        id: Some(id),
        own: None,
        question: None,
        asked: Some(p.host().call(&asked, p.signal())),
        started: false,
        came: None,
    }
}

/// Keeps each answer that came by now; true once every member ended. Starts a member only with
/// `start`, and only while it is not cancelled.
fn take_came(members: &mut [Member], cx: &mut Context<'_>, start: Option<&CancelToken>) -> bool {
    for member in members.iter_mut() {
        let Some(asked) = member.asked.as_mut() else {
            continue;
        };
        // A member not yet polled at the stop never runs.
        if !member.started && start.is_none_or(CancelToken::is_cancelled) {
            continue;
        }
        member.started = true;
        if let Poll::Ready(came) = asked.as_mut().poll(cx) {
            member.came = Some(came);
            member.asked = None;
        }
    }
    members.iter().all(|member| member.asked.is_none())
}

/// Ends once every member ended, or at the stop; works the outbox meanwhile. A stop, the
/// outbox's too, starts no member.
async fn or_stop(p: &RunPort, members: &mut [Member]) {
    let signal = p.signal().clone();
    if signal.is_cancelled() {
        return;
    }
    let mut stopped = pin!(signal.cancelled());
    poll_fn(|cx| {
        p.listen(cx);
        if take_came(members, cx, Some(&signal)) || stopped.as_mut().poll(cx).is_ready() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

/// Runs a step's calls: a run of concurrent neighbours goes together, any other call alone.
/// Once every member ended, or at the stop, the group is judged at rest. A parking call is the
/// engine's to answer; the calls after it are not asked. The step's results share `share`
/// characters; each call is asked with what is left.
async fn run_calls(
    p: &RunPort,
    step_id: &str,
    calls: &[ReplyPartCall],
    tools: &Listed,
    share: usize,
) -> Result<CallsEnded, ConversationError> {
    let signal = p.signal().clone();
    let mut left = share;
    let mut at = 0;
    while at < calls.len() {
        let room = left as u64;
        let mut group = p
            .quiet(|| {
                let mut members = Vec::new();
                let front = p.live_front();
                let live = &front.listed;
                let drift = drift_of(tools, live);
                let together = |call: Option<&ReplyPartCall>| {
                    call.and_then(|call| live.get(&call.name).or_else(|| tools.get(&call.name)))
                        .is_some_and(|tool| {
                            tool.listing.concurrent.is_some() && tool.listing.parks.is_none()
                        })
                };
                while at < calls.len() && !signal.is_cancelled() {
                    let call = &calls[at];
                    members.push(ask(p, step_id, call, tools, live, &drift, room));
                    at += 1;
                    if !together(Some(call)) || !together(calls.get(at)) {
                        break;
                    }
                }
                members
            })
            .await?;
        if group.is_empty() {
            return Ok(CallsEnded::Stopped);
        }
        or_stop(p, &mut group).await;
        // One judgment: whether stopped, and what is there.
        let live = p
            .quiet_polled(|cx| {
                take_came(&mut group, cx, None);
                !signal.is_cancelled()
            })
            .await?;
        let question = group.last_mut().and_then(|member| member.question.take());
        let lengths: Vec<usize> = group
            .iter()
            .map(|member| match (&member.own, &member.came) {
                (Some(answer), _) | (None, Some(Ok(answer))) => text_length(&answer.result.text),
                _ => 0,
            })
            .collect();
        let rooms = shared_rooms(&lengths, left);
        let mut failure = None;
        for (member, room) in group.into_iter().zip(rooms) {
            match (member.own, member.came) {
                (Some(whole), _) | (None, Some(Ok(whole))) => {
                    let (answer, _) = cut_answer(whole, room);
                    // A marker alone can pass a room under its length.
                    left = left.saturating_sub(text_length(&answer.result.text));
                    p.land(tool_result(p, step_id, member.index, answer))
                        .await?;
                }
                // A failure after the stop is the host letting go.
                (None, Some(Err(error))) if live => {
                    failure.get_or_insert(error);
                }
                _ => {
                    if let Some(id) = member.id {
                        p.tell(LiveFrame::ToolCancelled(LiveFrameToolCancelled { id }))
                            .await?;
                    }
                }
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        if !live {
            return Ok(CallsEnded::Stopped);
        }
        // Landed results enter the ledger in call order.
        if at < calls.len() && question.is_none() {
            let files = p
                .quiet(|| {
                    let history = history_of(&p.thread(), false);
                    let elided: HashSet<String> = history.covers.elided.iter().cloned().collect();
                    visible_files_of(&history.runs, &elided, &history.restored)
                })
                .await?;
            match asked(p, || p.host().seen(p.run_id(), &files)).await? {
                None => return Ok(CallsEnded::Stopped),
                Some(seen) => seen?,
            }
        }
        if let Some(question) = question {
            for call in &calls[at..] {
                let answer = own_answer(CallStatus::Cancelled, NOT_RUN);
                p.land(tool_result(p, step_id, call.index as u64, answer))
                    .await?;
            }
            return Ok(CallsEnded::Parked(question));
        }
    }
    Ok(CallsEnded::Ran)
}

/// Works a started run to its end. The caller records how it ended.
pub async fn work_run(p: &RunPort) -> Result<RunEnded, ConversationError> {
    let options = p.options();
    let run_id = p.run_id().to_owned();
    let (model, session, effort) = p
        .quiet(|| {
            let thread = p.thread();
            let session = thread
                .branched_from
                .as_ref()
                .map_or_else(|| thread.id.clone(), |held| held.root.clone());
            let own = run_of(&thread, &run_id);
            let model = own.and_then(|run| run.model.clone());
            (model, session, own.and_then(effort_of))
        })
        .await?;
    let schema = answer_schema(p.answer());
    let run = p.engine().begin();
    let mut steps = p.quiet(|| steps_of(&p.thread(), &run_id)).await?;
    let mut taken: u64 = 0;
    let mut corrections = 0;
    // Steps whose thoughts a host refused.
    let mut bare: HashSet<String> = HashSet::new();
    // Entries the next step's request does not fit.
    let mut out: HashSet<String> = HashSet::new();
    let mut refit: Option<Refit> = None;

    let Some(model) = model else {
        return ended_as(p, notice(NoticeKind::NoModel, None, None)).await;
    };
    loop {
        let planned = asked(p, || p.engine().routes(&model, &options.use_)).await?;
        let Some(planned) = planned else {
            return Ok(STOPPED);
        };
        let mut routes = match planned {
            Planned::Routes(routes) => routes,
            Planned::Unresolved(held) => {
                return ended_as(p, Ended::Notice(refused(&held))).await;
            }
        };
        if routes
            .candidates
            .iter()
            .all(|route| out.contains(&route.entry.id))
        {
            return ended_as(p, too_long(&routes.candidates[0])).await;
        }
        routes
            .candidates
            .retain(|route| !out.contains(&route.entry.id));

        let primary = &routes.candidates[0];
        let cache = cache_of(p, primary);
        let lifetime_ms = cache_lifetime_ms(&cache, None);
        let fixed = Fixed {
            fingerprint: fixed_fingerprint(
                &primary.binding.id,
                &cache,
                schema.as_ref(),
                &primary.key,
                lifetime_ms,
            ),
            lifetime_ms,
        };
        let candidates = &routes.candidates;
        let (front, fitted) = fronted_history(p, &run, candidates, &fixed, schema.as_ref()).await?;
        let (history, floating_chars) = match fitted {
            Fitted::History {
                history,
                floating_chars,
            } => (*history, floating_chars),
            Fitted::Ended(ended) => return Ok(ended),
        };
        let mut runs = history.runs.clone();
        for step in runs.iter_mut().flat_map(|run| &mut run.steps) {
            if bare.contains(&step.id) {
                step.thoughts_retired = Some(());
            }
        }
        let elided: HashSet<String> = history.covers.elided.iter().cloned().collect();
        let mut turns = read_turns(&history.restored);
        turns.extend(turns_of(&runs, &elided));
        let files = visible_files_of(&history.runs, &elided, &history.restored);
        match asked(p, || p.host().seen(&run_id, &files)).await? {
            None => return Ok(STOPPED),
            Some(seen) => seen?,
        }
        let noted = match asked(p, || p.host().state(&run_id)).await? {
            None => return Ok(STOPPED),
            Some(state) => state?,
        };
        let now = p.live_front();
        let changed = drift_reminder(
            &front.listed,
            &now.listed,
            &drift_of(&front.listed, &now.listed),
        );
        let state: Vec<_> = changed.into_iter().chain(noted).collect();
        let mode = options.mode.as_ref().map(mode_block).unwrap_or_default();
        // Always include mode notice.
        let mode_chars = if mode.is_empty() {
            0
        } else {
            text_length(mode.as_str()) + text_length(STATE_GAP)
        };
        let floated = capped_reminder_blocks(&state, floating_chars.saturating_sub(mode_chars));
        let state: Vec<&str> = [mode.as_str(), floated.as_str()]
            .into_iter()
            .filter(|block| !block.is_empty())
            .collect();

        let shared = Shared {
            system: front.system.clone(),
            summary: history
                .summary
                .as_ref()
                .filter(|held| !held.text.is_empty())
                .map(|held| history_summary(&held.text)),
            history: turns,
            state: (!state.is_empty()).then(|| state.join(STATE_GAP)),
            tools: (!front.tools.is_empty()).then(|| front.tools.clone()),
            schema: schema.clone(),
            session: session.clone(),
            effort,
        };
        // Checked whole, after state and rendering: a route it does not fit is left out.
        let sizer = p.sizer();
        let measured = sizer.measure(PromptParts {
            system: &shared.system,
            summary: shared.summary.as_deref(),
            history: &shared.history,
            state: shared.state.as_deref(),
            tools: shared.tools.as_deref(),
            schema: shared.schema.as_ref().map(|schema| &schema.json),
        });
        let mut over: Vec<String> = routes
            .candidates
            .iter()
            .filter(|route| !sizer.fits(Some(&SizedView::from(&route.view)), &measured))
            .map(|route| route.entry.id.clone())
            .collect();
        // A rebuilt request no smaller than the refused one is not sent.
        if let Some(held) = &refit
            && measured.chars >= held.chars
            && routes
                .candidates
                .iter()
                .any(|route| route.entry.id == held.entry)
        {
            over.push(held.entry.clone());
        }
        if !over.is_empty() {
            out.extend(over);
            continue;
        }
        let (step_id, state) = match &refit {
            Some(held) => (held.step_id.clone(), Arc::clone(&held.state)),
            None => {
                steps += 1;
                taken += 1;
                let step_id = format!("{run_id}.{steps}");
                p.tell(LiveFrame::StepStarted(LiveFrameStepStarted {
                    run_id: run_id.clone(),
                    step_id: step_id.clone(),
                    model: model.clone(),
                }))
                .await?;
                (step_id, Arc::new(StepState::new()))
            }
        };

        let streamed = stream_step(p, &run, &step_id, &routes, &shared, &state).await?;
        let (result, route) = match streamed {
            Attempt::Served { value, route } => (value, route),
            Attempt::Failed {
                outcome,
                failure,
                route,
            } => {
                let category = failure.as_ref().map(|held| held.category);
                // A host refused thought state another host made: once more without it.
                if category == Some(FailureCategory::ReplayRejected)
                    && carries_thoughts(&shared.history)
                {
                    let steps = runs.iter().flat_map(|run| &run.steps);
                    bare.extend(steps.map(|step| step.id.clone()));
                    if refit.is_none() {
                        taken -= 1;
                    }
                    continue;
                }
                // The first refusal in a step teaches the sizer; a second leaves its route out.
                if let (Some(FailureCategory::ContextLength), Some(route)) = (category, route) {
                    if refit.is_none() {
                        p.refused(&measured, Some(&SizedView::from(&route.view)));
                    } else {
                        out.insert(route.entry.id.clone());
                    }
                    refit = Some(Refit {
                        step_id,
                        state,
                        chars: measured.chars,
                        entry: route.entry.id.clone(),
                    });
                    continue;
                }
                return ended_as(p, outcome).await;
            }
        };
        out.clear();
        refit = None;

        if let Some(usage) = &result.usage {
            p.observe(&measured, usage.input);
        }
        p.land(ThreadEvent::StepEnded(ThreadEventStepEnded {
            id: step_id.clone(),
            run_id: run_id.clone(),
            at: p.now(),
            producer: producer_of(route, result.serving.host.as_deref()),
            parts: stored_parts(&result.parts),
            finish: Some(result.finish.as_str().to_owned()),
            tokens: tokens_of(result.usage.as_ref()),
            cost: Some(step_cost(
                result.usage.as_ref(),
                route.view.price.as_ref(),
                long_cache(&options.tag, route),
            )),
            generation: result.serving.generation_id.clone(),
        }))
        .await?;

        if result.finish == FinishReason::Length {
            return ended_as(p, notice(NoticeKind::OutputCut, None, None)).await;
        }
        if result.finish == FinishReason::ContentFilter {
            return ended_as(p, notice(NoticeKind::Refused, None, Some(route))).await;
        }
        let calls = reply_calls(&result);
        let share = step_share_of(
            &budget_of(tightest_of(&run, &routes.candidates).as_ref()),
            &p.sizer(),
        );
        match run_calls(p, &step_id, &calls, &front.listed, share).await? {
            CallsEnded::Ran => {}
            CallsEnded::Stopped => return Ok(STOPPED),
            CallsEnded::Parked(question) => {
                p.quiet(|| p.closing()).await?;
                return Ok(RunEnded {
                    outcome: TurnOutcome::Parked,
                    finish: None,
                    held: Held {
                        question: Some(question),
                        ..NOTHING
                    },
                });
            }
        }
        let last = final_text(&result);
        let checked = p
            .answer()
            .filter(|_| calls.is_empty())
            .map(|answer| checked_answer(answer, &last))
            .transpose();
        let next = p
            .quiet(|| {
                if p.signal().is_cancelled() {
                    return Next::Ended(STOPPED);
                }
                let corrects = checked.is_err() && corrections < MAX_CORRECTIONS;
                // A message the cap leaves untaken trails the run.
                let more = !calls.is_empty() || p.waiting() > 0 || corrects;
                if more && options.step_cap.is_some_and(|cap| taken >= cap) {
                    p.capped();
                    return Next::Ended(STOPPED);
                }
                let joined = p.take();
                if !calls.is_empty() || !joined.is_empty() {
                    return Next::Again(p.take_all(joined, &step_id));
                }
                let answer = match checked {
                    Ok(answer) => answer,
                    Err(issues) if corrects => {
                        corrections += 1;
                        let text = answer_correction(&issues.join("\n"));
                        return Next::Again(p.correct(text, &step_id));
                    }
                    Err(issues) => {
                        let late = p.close();
                        if !late.is_empty() {
                            return Next::Again(p.take_all(late, &step_id));
                        }
                        return Next::Ended(RunEnded {
                            outcome: TurnOutcome::SchemaFailed,
                            finish: None,
                            held: Held {
                                issues: Some(issues),
                                last: Some(last),
                                ..NOTHING
                            },
                        });
                    }
                };
                // A message that joined after the take goes round again.
                let late = p.close();
                if !late.is_empty() {
                    return Next::Again(p.take_all(late, &step_id));
                }
                Next::Ended(RunEnded {
                    outcome: TurnOutcome::Done,
                    finish: Some(result.finish.as_str().to_owned()),
                    held: Held { answer, ..NOTHING },
                })
            })
            .await?;
        match next {
            Next::Ended(ended) => return Ok(ended),
            Next::Again(landing) => landing.await?,
        }
    }
}
