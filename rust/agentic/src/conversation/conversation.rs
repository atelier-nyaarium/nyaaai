//! One headless conversation: a record, the runs a host starts on it, and what each run asks its host.
//!
//! Everything the host is sent with no answer owed, an event to store or a frame to show, goes on
//! one outbox and leaves it one at a time in the order queued. The outbox moves whenever something
//! waits on it: a landing, a frame, `settled`, or a run's wait on the host.

use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fmt;
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Wake, Waker};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{
    AnswerSpec, CompactionModel, ConversationOptions, ConversationRefusal, LiveFrame,
    LiveFrameHeld, LiveFrameReleased, LiveFrameRetry, MessageInput, StopReason, ToolAnswer,
    ToolCall, TurnResult,
};
use nyaaai_contract::shapes::health::Notice;
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::thread::{KnownEntry, RunEnd, Thread, TurnOutcome};
use nyaaai_contract::shapes::thread_event::{
    ThreadEvent, ThreadEventCut, ThreadEventCutMode, ThreadEventMessage, ThreadEventMessageBound,
    ThreadEventMessageTaken, ThreadEventMessageWithdrawn, ThreadEventRedo, ThreadEventRewind,
    ThreadEventRunLive, ThreadEventRunSettled, ThreadEventRunStarted, ThreadEventStopRequested,
    ThreadEventTurnEnd, ThreadEventUncut,
};
use nyaaai_contract::time::{Deadline, Ended as LimitEnd, Scheduler, deadline};

use super::answer::answer_problems;
use super::ask::AskDeps;
use super::budget::TokenEstimator;
use super::compaction::{SummaryDeps, Through, ThroughEnd, ThroughWork, summary_through};
use super::port::Held;
use super::run::work_run;
use crate::engine::Engine;
use crate::lifecycle::lifecycle::{CallEnd, RunRoute};
use crate::provider::resolver::Planned;
use crate::thread::apply::apply_event;
use crate::thread::branch::{BranchInit, branch_of};
use crate::thread::entries::{known_entries, plan_cut, redoable, rewindable, working_run};

////////////////////////////////
//  Interfaces & Types

/// What a host or the record throws.
pub type ConversationError = Box<dyn Error + Send + Sync>;

/// A refusal, or what was done; an error is a host's or the record's.
pub type Answered<T, R = ConversationRefusal> = Result<Result<T, R>, ConversationError>;

/// Why a compaction was refused. `notice` says why one failed.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    pub refusal: ConversationRefusal,
    pub notice: Option<Notice>,
}

impl From<ConversationRefusal> for Refused {
    fn from(refusal: ConversationRefusal) -> Self {
        Self {
            refusal,
            notice: None,
        }
    }
}

/// The failed store's own error, given to every waiter after it.
#[derive(Debug, Clone)]
pub struct SharedError(Arc<dyn Error + Send + Sync>);

impl SharedError {
    /// The error the store failed with.
    pub fn inner(&self) -> &(dyn Error + 'static) {
        &*self.0
    }
}

impl From<ConversationError> for SharedError {
    fn from(error: ConversationError) -> Self {
        Self(Arc::from(error))
    }
}

impl fmt::Display for SharedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Error for SharedError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.inner())
    }
}

/// What a conversation asks of its host. A future's work before its first await runs at the call.
pub trait ConversationHost: Send + Sync {
    /// Ends once the event is stored.
    fn store(&self, event: &ThreadEvent) -> BoxFuture<'static, Result<(), ConversationError>>;

    /// The state note for the next step, or none.
    fn state(&self, run_id: &str) -> BoxFuture<'static, Result<Option<String>, ConversationError>>;

    /// Runs one call. The token ends at a stop.
    fn call(
        &self,
        call: &ToolCall,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>>;

    /// The files the next request has in view.
    fn seen(
        &self,
        run_id: &str,
        files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>>;

    /// The compaction model set now, or none. Without it, history that does not fit is dropped.
    fn compactor(&self) -> BoxFuture<'static, Result<Option<CompactionModel>, ConversationError>> {
        Box::pin(async { Ok(None) })
    }

    /// Shown while a run works; never stored.
    fn live(&self, _frame: &LiveFrame) {}
}

/// The parts of a composed engine a run uses; a tester gives its own.
pub trait ConversationEngine: Send + Sync {
    fn routes<'a>(&'a self, model: &'a str, use_: &'a ModelUse) -> BoxFuture<'a, Planned>;

    fn begin(&self) -> RunRoute;
}

impl ConversationEngine for Engine {
    fn routes<'a>(&'a self, model: &'a str, use_: &'a ModelUse) -> BoxFuture<'a, Planned> {
        Box::pin(self.resolver.routes(model, use_))
    }

    fn begin(&self) -> RunRoute {
        self.lifecycle.begin()
    }
}

pub struct ConversationDeps {
    pub engine: Arc<dyn ConversationEngine>,
    pub host: Arc<dyn ConversationHost>,
    /// Stamps each event and times a run's deadline.
    pub scheduler: Arc<dyn Scheduler>,
    /// Names messages, runs, notices and turn ends.
    pub ids: Arc<dyn Ids + Send + Sync>,
    pub thread: Thread,
    pub options: ConversationOptions,
    /// Ready when whoever asks this conversation is at rest. Its run waits for that too.
    pub ready: Option<Ready>,
}

/// Polled in the same step as what it lets act.
pub type Ready = Arc<dyn Fn(&mut Context<'_>) -> Poll<Result<(), ConversationError>> + Send + Sync>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SendOptions {
    /// The run stops after this long.
    pub deadline_ms: Option<i64>,
    /// The final answer holds this, or the run ends `schemaFailed`.
    pub answer: Option<AnswerSpec>,
}

struct WorkingState {
    stopped: Option<StopReason>,
    /// Joined messages no step has taken, oldest first.
    waiting: Vec<String>,
    /// False once the run takes no more messages.
    taking: bool,
    /// The run's end is decided; a stop changes nothing.
    closed: bool,
}

struct Working {
    id: String,
    stop: CancelToken,
    /// Ends at a stop or the deadline.
    signal: CancelToken,
    state: Mutex<WorkingState>,
}

impl Working {
    fn state(&self) -> MutexGuard<'_, WorkingState> {
        locked(&self.state)
    }
}

/// What the host is sent with no answer owed.
enum Item {
    /// Events landing back to back.
    Land(VecDeque<ThreadEvent>),
    Tell(LiveFrame),
}

struct Queued {
    ticket: u64,
    item: Item,
}

/// The one queue of events and frames, worked one at a time.
#[derive(Default)]
struct Outbox {
    queue: VecDeque<Queued>,
    /// What a run made, in the order made; each joins the queue once it is empty.
    run_side: VecDeque<Queued>,
    /// The store of the front item's latest event.
    flight: Option<BoxFuture<'static, Result<(), ConversationError>>>,
    /// A store failed: the working copy is ahead of the host's record.
    broken: Option<SharedError>,
    working: bool,
    tickets: u64,
    done: HashMap<u64, Result<(), ConversationError>>,
    /// Items nobody waits for.
    detached: HashSet<u64>,
}

impl Outbox {
    fn finish(&mut self, ticket: u64, result: Result<(), ConversationError>) {
        if !self.detached.remove(&ticket) {
            self.done.insert(ticket, result);
        }
    }

    fn idle(&self) -> bool {
        self.queue.is_empty() && self.flight.is_none()
    }

    /// Nothing queued and nothing the run made waits.
    fn quiet(&self) -> bool {
        self.idle() && self.run_side.is_empty()
    }

    fn ticket(&mut self) -> u64 {
        self.tickets += 1;
        self.tickets
    }
}

/// The outbox's next move, made with no lock held.
enum Move {
    Apply(Box<ThreadEvent>),
    Tell(u64, Box<LiveFrame>),
    Again,
    Rest,
}

/// Wakes every waiter; a store wakes this.
#[derive(Default)]
struct Waiters(Mutex<Vec<Waker>>);

impl Waiters {
    fn add(&self, waker: &Waker) {
        let mut held = locked(&self.0);
        if !held.iter().any(|each| each.will_wake(waker)) {
            held.push(waker.clone());
        }
    }
}

impl Wake for Waiters {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let held = std::mem::take(&mut *locked(&self.0));
        for waker in held {
            waker.wake();
        }
    }
}

struct Inner {
    engine: Arc<dyn ConversationEngine>,
    host: Arc<dyn ConversationHost>,
    scheduler: Arc<dyn Scheduler>,
    ids: Arc<dyn Ids + Send + Sync>,
    options: ConversationOptions,
    ready: Option<Ready>,
    thread: Mutex<Thread>,
    /// Characters per token, from the steps so far.
    estimator: Mutex<TokenEstimator>,
    working: Mutex<Option<Arc<Working>>>,
    /// Stops the compaction made between runs.
    compacting: Mutex<Option<CancelToken>>,
    outbox: Mutex<Outbox>,
    waiters: Arc<Waiters>,
}

////////////////////////////////
//  Functions & Helpers

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn kind_of(event: &ThreadEvent) -> String {
    event
        .encode()
        .get("kind")
        .and_then(|kind| kind.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn message_event(id: &str, at: f64, input: MessageInput) -> ThreadEvent {
    ThreadEvent::Message(ThreadEventMessage {
        id: id.to_owned(),
        at,
        engine: None,
        text: input.text,
        files: input.files,
        note: input.note,
        slots: input.slots,
    })
}

fn bound(message: &str, run_id: &str, starts_run: bool) -> ThreadEvent {
    ThreadEvent::MessageBound(ThreadEventMessageBound {
        message: message.to_owned(),
        run_id: run_id.to_owned(),
        starts_run,
    })
}

/// A summarizer's frame as this run's own; none but its waits are shown.
fn waiting_frame(frame: &LiveFrame, run_id: &str) -> Option<LiveFrame> {
    let run_id = run_id.to_owned();
    match frame.clone() {
        LiveFrame::Held(held) => Some(LiveFrame::Held(LiveFrameHeld { run_id, ..held })),
        LiveFrame::Released(_) => Some(LiveFrame::Released(LiveFrameReleased { run_id })),
        LiveFrame::Retry(held) => Some(LiveFrame::Retry(LiveFrameRetry { run_id, ..held })),
        _ => None,
    }
}

fn run_end(outcome: TurnOutcome) -> RunEnd {
    RunEnd::parse(outcome.as_str()).unwrap_or(RunEnd::Failed)
}

/// Decides the run's end and queues it as one item, at rest.
fn closed(inner: &Arc<Inner>, run: &Working, outcome: TurnOutcome, held: Held) -> Waiter {
    {
        let mut state = run.state();
        state.taking = false;
        state.closed = true;
    }
    let now = inner.now();
    inner.from_run(Item::Land(VecDeque::from([
        ThreadEvent::TurnEnd(ThreadEventTurnEnd {
            id: inner.ids.new_id(),
            run_id: run.id.clone(),
            at: now,
            outcome,
            answer: held.answer,
            question: held.question,
            issues: held.issues,
            last: held.last,
        }),
        ThreadEvent::RunSettled(ThreadEventRunSettled {
            run_id: run.id.clone(),
            at: now,
            end: run_end(outcome),
        }),
    ])))
}

impl Inner {
    fn thread(&self) -> MutexGuard<'_, Thread> {
        locked(&self.thread)
    }

    fn working(&self) -> MutexGuard<'_, Option<Arc<Working>>> {
        locked(&self.working)
    }

    fn outbox(&self) -> MutexGuard<'_, Outbox> {
        locked(&self.outbox)
    }

    fn now(&self) -> f64 {
        self.scheduler.now_ms() as f64
    }

    fn busy(&self) -> bool {
        self.working().is_some()
            || self.compacting().is_some()
            || working_run(&self.thread()).is_some()
    }

    fn compacting(&self) -> MutexGuard<'_, Option<CancelToken>> {
        locked(&self.compacting)
    }

    /// What a summary is asked with.
    fn summary_deps(&self, signal: &CancelToken) -> SummaryDeps {
        SummaryDeps {
            ask: AskDeps {
                engine: Arc::clone(&self.engine),
                scheduler: Arc::clone(&self.scheduler),
                ids: Arc::clone(&self.ids),
            },
            tag: self.options.tag.clone(),
            estimator: *locked(&self.estimator),
            signal: signal.clone(),
            ready: None,
            live: None,
        }
    }

    /// Queues behind everything queued before; the waiter ends once it was worked.
    fn queue(self: &Arc<Self>, item: Item) -> Waiter {
        let mut outbox = self.outbox();
        let ticket = outbox.ticket();
        outbox.queue.push_back(Queued { ticket, item });
        self.waiter(ticket)
    }

    /// Queues what a run made once the queue is empty, after what the run made before it.
    fn from_run(self: &Arc<Self>, item: Item) -> Waiter {
        let mut outbox = self.outbox();
        let ticket = outbox.ticket();
        outbox.run_side.push_back(Queued { ticket, item });
        self.waiter(ticket)
    }

    fn waiter(self: &Arc<Self>, ticket: u64) -> Waiter {
        Waiter {
            inner: Arc::clone(self),
            ticket,
            settled: false,
        }
    }

    fn land(self: &Arc<Self>, events: Vec<ThreadEvent>) -> Waiter {
        self.queue(Item::Land(events.into()))
    }

    /// The front item's next move; at rest, the run's next item joins the queue.
    fn next_move(&self) -> Move {
        let mut outbox = self.outbox();
        if outbox.queue.is_empty()
            && let Some(joining) = outbox.run_side.pop_front()
        {
            match outbox.broken.clone() {
                Some(error) => outbox.finish(joining.ticket, Err(error.into())),
                None => outbox.queue.push_back(joining),
            }
            return Move::Again;
        }
        let Some(front) = outbox.queue.front_mut() else {
            return Move::Rest;
        };
        let ticket = front.ticket;
        let event = match &mut front.item {
            Item::Tell(_) => {
                let Some(Queued {
                    item: Item::Tell(frame),
                    ..
                }) = outbox.queue.pop_front()
                else {
                    return Move::Again;
                };
                return Move::Tell(ticket, Box::new(frame));
            }
            Item::Land(events) => events.pop_front(),
        };
        if let Some(error) = outbox.broken.clone() {
            outbox.queue.pop_front();
            outbox.finish(ticket, Err(error.into()));
            return Move::Again;
        }
        match event {
            Some(event) => Move::Apply(Box::new(event)),
            None => {
                outbox.queue.pop_front();
                outbox.finish(ticket, Ok(()));
                Move::Again
            }
        }
    }

    /// Ends the front item early; the rest of its events are dropped.
    fn fail_front(&self, error: ConversationError) {
        let mut outbox = self.outbox();
        if let Some(front) = outbox.queue.pop_front() {
            outbox.finish(front.ticket, Err(error));
        }
    }

    /// Works the outbox until it is empty or a store is out; a nested call leaves it to the outer one.
    fn work(&self) {
        {
            let mut outbox = self.outbox();
            if outbox.working {
                return;
            }
            outbox.working = true;
        }
        let waker = Waker::from(Arc::clone(&self.waiters));
        let mut cx = Context::from_waker(&waker);
        let mut moved = false;
        loop {
            let flight = self.outbox().flight.take();
            if let Some(mut flight) = flight {
                match flight.as_mut().poll(&mut cx) {
                    Poll::Pending => {
                        self.outbox().flight = Some(flight);
                        break;
                    }
                    Poll::Ready(Ok(())) => {}
                    Poll::Ready(Err(error)) => {
                        let shared = SharedError::from(error);
                        self.outbox().broken = Some(shared.clone());
                        self.fail_front(shared.into());
                        // The run can record nothing more.
                        let run = self.working().clone();
                        if let Some(run) = run {
                            run.stop.cancel();
                        }
                    }
                }
                moved = true;
                continue;
            }
            match self.next_move() {
                Move::Rest => break,
                Move::Again => moved = true,
                Move::Tell(ticket, frame) => {
                    self.host.live(&frame);
                    self.outbox().finish(ticket, Ok(()));
                    moved = true;
                }
                Move::Apply(event) => {
                    let event = *event;
                    if let Err(refusal) = apply_event(&mut self.thread(), event.clone()) {
                        let error = format!(
                            "The record refused {}: {}.",
                            kind_of(&event),
                            refusal.as_str()
                        );
                        self.fail_front(error.into());
                        moved = true;
                        continue;
                    }
                    let flight = self.host.store(&event);
                    self.outbox().flight = Some(flight);
                }
            }
        }
        self.outbox().working = false;
        if moved {
            self.waiters.wake_by_ref();
        }
    }

    /// At rest: nothing queued and nothing the run made waits; a failed store's error once broken.
    fn rest(&self, cx: &Context<'_>) -> Option<Result<(), ConversationError>> {
        self.waiters.add(cx.waker());
        self.work();
        let outbox = self.outbox();
        if !outbox.quiet() {
            return None;
        }
        Some(match &outbox.broken {
            Some(error) => Err(error.clone().into()),
            None => Ok(()),
        })
    }

    /// As `rest`, whoever asks this conversation included.
    fn all_rest(&self, cx: &mut Context<'_>) -> Poll<Result<(), ConversationError>> {
        loop {
            match self.rest(cx) {
                None => return Poll::Pending,
                Some(Err(error)) => return Poll::Ready(Err(error)),
                Some(Ok(())) => {}
            }
            let Some(ready) = &self.ready else {
                return Poll::Ready(Ok(()));
            };
            match ready(cx) {
                Poll::Ready(Ok(())) => {}
                waiting => return waiting,
            }
            // The asker may have queued something here.
            if self.outbox().quiet() {
                return Poll::Ready(Ok(()));
            }
        }
    }

    fn broken(&self) -> Option<SharedError> {
        self.outbox().broken.clone()
    }
}

////////////////////////////////
//  Waiters

/// One queued item, until it was worked; dropped, it is still worked.
pub struct Waiter {
    inner: Arc<Inner>,
    ticket: u64,
    settled: bool,
}

impl Waiter {
    /// Its result if it was worked, without moving the outbox.
    fn taken(&mut self) -> Option<Result<(), ConversationError>> {
        let held = self.inner.outbox().done.remove(&self.ticket)?;
        self.settled = true;
        Some(held)
    }
}

impl Future for Waiter {
    type Output = Result<(), ConversationError>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.inner.waiters.add(cx.waker());
        self.inner.work();
        match self.taken() {
            Some(result) => Poll::Ready(result),
            None => Poll::Pending,
        }
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        {
            let mut outbox = self.inner.outbox();
            if outbox.done.remove(&self.ticket).is_some() {
                return;
            }
            outbox.detached.insert(self.ticket);
        }
        // Nothing awaits it; whoever waits works it.
        self.inner.waiters.wake_by_ref();
    }
}

////////////////////////////////
//  The run's port

/// What a run reads and does through its conversation.
#[derive(Clone)]
pub struct RunPort {
    inner: Arc<Inner>,
    run: Arc<Working>,
    limit: Option<Arc<Deadline>>,
    answer: Option<AnswerSpec>,
}

impl RunPort {
    pub fn engine(&self) -> &dyn ConversationEngine {
        &*self.inner.engine
    }

    pub fn host(&self) -> &dyn ConversationHost {
        &*self.inner.host
    }

    pub fn options(&self) -> &ConversationOptions {
        &self.inner.options
    }

    pub fn new_id(&self) -> String {
        self.inner.ids.new_id()
    }

    pub fn now(&self) -> f64 {
        self.inner.now()
    }

    pub fn run_id(&self) -> &str {
        &self.run.id
    }

    /// Ends at a stop or the run's deadline.
    pub fn signal(&self) -> &CancelToken {
        &self.run.signal
    }

    /// Which ended the signal: the deadline, or a stop.
    pub fn ended(&self) -> Option<CallEnd> {
        if self.run.state().stopped == Some(StopReason::Deadline) {
            return Some(CallEnd::Deadline);
        }
        self.limit
            .as_ref()
            .and_then(|limit| limit.ended())
            .map(|ended| match ended {
                LimitEnd::Deadline => CallEnd::Deadline,
                LimitEnd::Caller => CallEnd::Caller,
            })
    }

    pub fn estimator(&self) -> TokenEstimator {
        *locked(&self.inner.estimator)
    }

    /// What a provider billed for a prompt this long.
    pub fn observe(&self, chars: f64, prompt_tokens: f64) {
        locked(&self.inner.estimator).observe(chars, prompt_tokens);
    }

    /// What a summary is asked with: each request waits for this conversation's rest.
    pub fn summary_deps(&self) -> SummaryDeps {
        let (resting, shown) = (Arc::clone(&self.inner), self.clone());
        SummaryDeps {
            ready: Some(Arc::new(move |cx| resting.all_rest(cx))),
            live: Some(Arc::new(move |frame| {
                if let Some(frame) = waiting_frame(frame, shown.run_id()) {
                    drop(shown.tell(frame));
                }
            })),
            ..self.inner.summary_deps(self.signal())
        }
    }

    /// The working copy; never held across an await.
    pub fn thread(&self) -> MutexGuard<'_, Thread> {
        self.inner.thread()
    }

    /// Queued at rest, after what the run made before it; ends once the host stored the event.
    /// Dropped, it still lands.
    pub fn land(&self, event: ThreadEvent) -> Waiter {
        self.inner.from_run(Item::Land(VecDeque::from([event])))
    }

    /// As `land`, for a frame; ends once shown.
    pub fn tell(&self, frame: LiveFrame) -> Waiter {
        self.inner.from_run(Item::Tell(frame))
    }

    /// Acts at a moment nothing waits to be stored or shown, in the same step as the check.
    pub async fn quiet<T>(&self, act: impl FnOnce() -> T) -> Result<T, ConversationError> {
        self.quiet_polled(|_| act()).await
    }

    /// As `quiet`; the act may take what is ready now.
    pub async fn quiet_polled<T>(
        &self,
        act: impl FnOnce(&mut Context<'_>) -> T,
    ) -> Result<T, ConversationError> {
        let mut act = Some(act);
        poll_fn(|cx| match self.inner.all_rest(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(error)) => Poll::Ready(Err(error)),
            Poll::Ready(Ok(())) => match act.take() {
                Some(act) => Poll::Ready(Ok(act(cx))),
                None => Poll::Pending,
            },
        })
        .await
    }

    /// Works the outbox while the run waits on something else.
    pub async fn alongside<T>(&self, future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        poll_fn(|cx| {
            self.listen(cx);
            future.as_mut().poll(cx)
        })
        .await
    }

    /// Moves the outbox; the waker hears when it moves again.
    pub fn listen(&self, cx: &Context<'_>) {
        self.inner.waiters.add(cx.waker());
        self.inner.work();
    }

    /// Joined messages no step has taken.
    pub fn waiting(&self) -> usize {
        self.run.state().waiting.len()
    }

    /// The joined messages that wait, taken now; `take_all` records them after that step.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.run.state().waiting)
    }

    /// Records the taken messages after that step, as one item.
    pub fn take_all(&self, messages: Vec<String>, after: &str) -> Waiter {
        let events = messages
            .into_iter()
            .map(|message| {
                ThreadEvent::MessageTaken(ThreadEventMessageTaken {
                    message,
                    after: Some(after.to_owned()),
                })
            })
            .collect();
        self.inner.from_run(Item::Land(events))
    }

    /// What the final answer must hold.
    pub fn answer(&self) -> Option<&AnswerSpec> {
        self.answer.as_ref()
    }

    /// Records an engine's message after that step, taken at once, as one item.
    pub fn correct(&self, text: String, after: &str) -> Waiter {
        let message = self.new_id();
        self.inner.from_run(Item::Land(VecDeque::from([
            ThreadEvent::Message(ThreadEventMessage {
                id: message.clone(),
                at: self.now(),
                engine: Some(()),
                text,
                files: None,
                note: None,
                slots: None,
            }),
            bound(&message, &self.run.id, false),
            ThreadEvent::MessageTaken(ThreadEventMessageTaken {
                message,
                after: Some(after.to_owned()),
            }),
        ])))
    }

    /// The step cap ended the run.
    pub fn capped(&self) {
        let mut state = self.run.state();
        state.stopped.get_or_insert(StopReason::StepCap);
        state.taking = false;
    }

    /// The run takes no more messages.
    pub fn closing(&self) {
        self.run.state().taking = false;
    }
}

////////////////////////////////
//  Conversation

/// Ends the run's hold on the conversation, however its send ends.
struct Clearing {
    inner: Arc<Inner>,
    limit: Option<Arc<Deadline>>,
}

impl Drop for Clearing {
    fn drop(&mut self) {
        if let Some(limit) = &self.limit {
            limit.clear();
        }
        *self.inner.working() = None;
    }
}

/// Ends a compaction's hold on the conversation, however it ends.
struct Compacting(Arc<Inner>);

impl Drop for Compacting {
    fn drop(&mut self) {
        *self.0.compacting() = None;
    }
}

#[derive(Clone)]
pub struct Conversation {
    inner: Arc<Inner>,
}

/// A conversation over a record a host stores.
pub fn open(deps: ConversationDeps) -> Conversation {
    Conversation {
        inner: Arc::new(Inner {
            engine: deps.engine,
            host: deps.host,
            scheduler: deps.scheduler,
            ids: deps.ids,
            options: deps.options,
            ready: deps.ready,
            thread: Mutex::new(deps.thread),
            estimator: Mutex::default(),
            working: Mutex::new(None),
            compacting: Mutex::new(None),
            outbox: Mutex::new(Outbox::default()),
            waiters: Arc::new(Waiters::default()),
        }),
    }
}

impl Conversation {
    /// The record as the events so far leave it.
    pub fn current(&self) -> Thread {
        self.inner.thread().clone()
    }

    /// Starts a run on a new message and answers how it ended.
    pub fn send(
        &self,
        input: MessageInput,
        options: SendOptions,
    ) -> BoxFuture<'static, Answered<TurnResult>> {
        let inner = Arc::clone(&self.inner);
        if let Some(error) = inner.broken() {
            return Box::pin(async move { Err(error.into()) });
        }
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let problems = options
            .answer
            .as_ref()
            .map_or_else(Vec::new, answer_problems);
        if !problems.is_empty() {
            let listed = problems.join(" ");
            return Box::pin(async move {
                Err(format!("The answer schema cannot be checked. {listed}").into())
            });
        }
        let (model, effort) = {
            let thread = inner.thread();
            (thread.model.clone(), thread.effort.clone())
        };
        let run_id = inner.ids.new_id();
        let message = inner.ids.new_id();
        let at = inner.now();
        let stop = CancelToken::new();
        let limit = options
            .deadline_ms
            .map(|ms| Arc::new(deadline(&*inner.scheduler, ms, &stop)));
        let signal = limit
            .as_ref()
            .map_or_else(|| stop.clone(), |limit| limit.token().clone());
        let run = Arc::new(Working {
            id: run_id,
            stop,
            signal: signal.clone(),
            state: Mutex::new(WorkingState {
                stopped: None,
                waiting: Vec::new(),
                taking: true,
                closed: false,
            }),
        });
        *inner.working() = Some(Arc::clone(&run));
        let clearing = Clearing {
            inner: Arc::clone(&inner),
            limit: limit.clone(),
        };
        // One item: a command made while it lands finds the run.
        let first = inner.land(vec![
            message_event(&message, at, input),
            ThreadEvent::RunStarted(ThreadEventRunStarted {
                id: run.id.clone(),
                at,
                model,
                effort,
                source: None,
                slots: None,
            }),
            bound(&message, &run.id, true),
            ThreadEvent::RunLive(ThreadEventRunLive {
                run_id: run.id.clone(),
                at,
            }),
        ]);
        Box::pin(async move {
            let _clearing = clearing;
            first.await?;

            let port = RunPort {
                inner: Arc::clone(&inner),
                run: Arc::clone(&run),
                limit: limit.clone(),
                answer: options.answer,
            };
            let ended = match work_run(&port).await {
                Ok(ended) => ended,
                Err(error) => {
                    if inner.broken().is_none() {
                        closed(&inner, &run, TurnOutcome::Failed, Held::default()).await?;
                    }
                    return Err(error);
                }
            };
            let stopped = {
                let mut state = run.state();
                if signal.is_cancelled() {
                    let by_deadline = limit
                        .as_ref()
                        .is_some_and(|limit| limit.ended() == Some(LimitEnd::Deadline));
                    state.stopped.get_or_insert(if by_deadline {
                        StopReason::Deadline
                    } else {
                        StopReason::Person
                    });
                }
                state.stopped
            };
            let (outcome, held) = if stopped.is_some() {
                (TurnOutcome::Stopped, Held::default())
            } else {
                (ended.outcome, ended.held)
            };
            closed(&inner, &run, outcome, held.clone()).await?;
            Ok(Ok(TurnResult {
                run_id: run.id.clone(),
                outcome,
                finish: if outcome == TurnOutcome::Done {
                    ended.finish
                } else {
                    None
                },
                stopped,
                answer: held.answer,
                question: held.question,
                issues: held.issues,
                last: held.last,
            }))
        })
    }

    /// Adds a message to the working run; the step after the current one sees it.
    pub fn steer(&self, input: MessageInput) -> BoxFuture<'static, Answered<String>> {
        let inner = Arc::clone(&self.inner);
        let run = inner.working().clone();
        let Some(run) = run.filter(|run| run.state().taking && !run.signal.is_cancelled()) else {
            return Box::pin(async { Ok(Err(ConversationRefusal::NoRun)) });
        };
        let message = inner.ids.new_id();
        run.state().waiting.push(message.clone());
        let landed = inner.land(vec![
            message_event(&message, inner.now(), input),
            bound(&message, &run.id, false),
        ]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(message))
        })
    }

    /// Takes back a steered message no step has taken.
    pub fn withdraw(&self, message: &str) -> BoxFuture<'static, Answered<()>> {
        let inner = Arc::clone(&self.inner);
        let run = inner.working().clone();
        let spliced = run.is_some_and(|run| {
            let mut state = run.state();
            let at = state.waiting.iter().position(|each| each == message);
            at.map(|at| state.waiting.remove(at)).is_some()
        });
        if !spliced {
            return Box::pin(async { Ok(Err(ConversationRefusal::Taken)) });
        }
        let landed = inner.land(vec![ThreadEvent::MessageWithdrawn(
            ThreadEventMessageWithdrawn {
                message: message.to_owned(),
            },
        )]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(()))
        })
    }

    /// Stops the working run, or a compaction between runs. The call in flight is dropped.
    pub fn interrupt(&self, reason: StopReason) {
        let compacting = self.inner.compacting().clone();
        if let Some(stop) = compacting {
            stop.cancel();
        }
        let Some(run) = self.inner.working().clone() else {
            return;
        };
        if run.state().closed || run.signal.is_cancelled() {
            return;
        }
        {
            let mut state = run.state();
            state.stopped = Some(reason);
            state.taking = false;
        }
        run.stop.cancel();
        // The run's next landing reports a failed store.
        drop(
            self.inner
                .land(vec![ThreadEvent::StopRequested(ThreadEventStopRequested {
                    run_id: run.id.clone(),
                    at: self.inner.now(),
                })]),
        );
    }

    /// Hides the runs from this message on. The next message deletes them.
    pub fn rewind(&self, message: &str) -> BoxFuture<'static, Answered<String>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let runs = rewindable(&inner.thread(), message);
        let Some(runs) = runs.filter(|runs| !runs.is_empty()) else {
            return Box::pin(async { Ok(Err(ConversationRefusal::Nothing)) });
        };
        let rewind = inner.ids.new_id();
        let landed = inner.land(vec![ThreadEvent::Rewind(ThreadEventRewind {
            id: rewind.clone(),
            at: inner.now(),
            entry: message.to_owned(),
            runs,
            slots: None,
        })]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(rewind))
        })
    }

    /// Undoes the latest rewind.
    pub fn redo(&self) -> BoxFuture<'static, Answered<()>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let rewind = redoable(&inner.thread()).map(str::to_owned);
        let Some(rewind) = rewind else {
            return Box::pin(async { Ok(Err(ConversationRefusal::Nothing)) });
        };
        let landed = inner.land(vec![ThreadEvent::Redo(ThreadEventRedo { rewind })]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(()))
        })
    }

    /// Clears everything through this row out of what a model is sent. The next message deletes it.
    pub fn clear_above(&self, row: &str) -> BoxFuture<'static, Answered<String>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let through = plan_cut(&inner.thread(), row);
        let Some(through) = through else {
            return Box::pin(async { Ok(Err(ConversationRefusal::Nothing)) });
        };
        let cut = inner.ids.new_id();
        let landed = inner.land(vec![ThreadEvent::Cut(ThreadEventCut {
            id: cut.clone(),
            at: inner.now(),
            mode: ThreadEventCutMode::Clear,
            through,
            summary: None,
        })]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(cut))
        })
    }

    /// As `clear_above`, leaving a summary of it. The conversation is busy until then.
    pub fn compact_above(&self, row: &str) -> BoxFuture<'static, Answered<String, Refused>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy.into())) });
        }
        let stop = CancelToken::new();
        *inner.compacting() = Some(stop.clone());
        let compacting = Compacting(Arc::clone(&inner));
        let row = row.to_owned();
        Box::pin(async move {
            let _compacting = compacting;
            poll_fn(|cx| inner.rest(cx).map_or(Poll::Pending, Poll::Ready)).await?;
            let thread = inner.thread().clone();
            let work = ThroughWork {
                thread: &thread,
                row: &row,
                use_: &inner.options.use_,
                host: &*inner.host,
            };
            let Through { rows, end } = summary_through(inner.summary_deps(&stop), work).await;
            for paid in rows {
                inner.land(vec![ThreadEvent::Usage(paid)]).await?;
            }
            let (through, summary) = match end {
                ThroughEnd::Done { through, summary } => (through, summary),
                ThroughEnd::Refused(refused) => return Ok(Err(*refused)),
                ThroughEnd::Threw(error) => return Err(error),
            };
            let cut = inner.ids.new_id();
            let landed = inner.land(vec![ThreadEvent::Cut(ThreadEventCut {
                id: cut.clone(),
                at: inner.now(),
                mode: ThreadEventCutMode::Compact,
                through,
                summary: Some(summary),
            })]);
            landed.await?;
            Ok(Ok(cut))
        })
    }

    /// Undoes a cut the next message has not made permanent.
    pub fn uncut(&self, cut: &str) -> BoxFuture<'static, Answered<()>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let held = known_entries(&inner.thread())
            .any(|entry| matches!(entry, KnownEntry::Cut(held) if held.id == cut));
        if !held {
            return Box::pin(async { Ok(Err(ConversationRefusal::Nothing)) });
        }
        let landed = inner.land(vec![ThreadEvent::Uncut(ThreadEventUncut {
            cut: cut.to_owned(),
        })]);
        Box::pin(async move {
            landed.await?;
            Ok(Ok(()))
        })
    }

    /// The rows shown at or above this row as a record of their own; the host stores and opens it.
    pub fn branch(&self, through: &str) -> Result<Thread, ConversationRefusal> {
        if self.inner.busy() {
            return Err(ConversationRefusal::Busy);
        }
        let id = self.inner.ids.new_id();
        let now = self.inner.now();
        branch_of(&self.inner.thread(), through, BranchInit { id: &id, now })
            .ok_or(ConversationRefusal::Nothing)
    }
}
