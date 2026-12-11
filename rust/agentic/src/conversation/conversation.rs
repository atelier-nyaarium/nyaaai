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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
use nyaaai_contract::shapes::reminder::{PinnedItem, Reminder};
use nyaaai_contract::shapes::thread::{Coverage, KnownEntry, RunEnd, Slots, Thread, TurnOutcome};
use nyaaai_contract::shapes::thread_event::{
    ThreadEvent, ThreadEventClear, ThreadEventMessage, ThreadEventMessageBound,
    ThreadEventMessageTaken, ThreadEventMessageWithdrawn, ThreadEventRedo, ThreadEventRewind,
    ThreadEventRunLive, ThreadEventRunSettled, ThreadEventRunStarted, ThreadEventStopRequested,
    ThreadEventSummary, ThreadEventTurnEnd, ThreadEventUncompact, ThreadRefusal,
};
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::{Deadline, Ended as LimitEnd, Scheduler, deadline};
use nyaaai_process::threads::{Answer, Answered as Awaited};

use super::answer::answer_problems;
use super::ask::AskDeps;
use super::budget::{Measured, RequestSizer, SizedView};
use super::compaction::{SummaryDeps, Through, ThroughEnd, ThroughWork, summary_through};
use super::front::{Front, front_of};
use super::port::Held;
use super::results::late_cut;
use super::run::work_run;
use crate::engine::Engine;
use crate::lifecycle::lifecycle::{CallEnd, RunRoute};
use crate::provider::resolver::Planned;
use crate::thread::apply::apply_event;
use crate::thread::branch::{BranchInit, branch_of};
use crate::thread::entries::{
    NO_COVER, clearable, known_entries, redoable, rewindable, uncompactable, working_run,
};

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
    /// One already shared stays as it is.
    fn from(error: ConversationError) -> Self {
        match error.downcast::<Self>() {
            Ok(shared) => *shared,
            Err(error) => Self(Arc::from(error)),
        }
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
    /// Ends once the event is stored. `thread` holds it already.
    fn store(
        &self,
        event: &ThreadEvent,
        thread: &Thread,
    ) -> BoxFuture<'static, Result<(), ConversationError>>;

    /// Floating reminders for each request.
    fn state(&self, run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>>;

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

    /// Runs work that outlives its caller.
    fn spawn(&self, work: BoxFuture<'static, ()>);
}

impl ConversationEngine for Engine {
    fn routes<'a>(&'a self, model: &'a str, use_: &'a ModelUse) -> BoxFuture<'a, Planned> {
        Box::pin(self.resolver.routes(model, use_))
    }

    fn begin(&self) -> RunRoute {
        self.lifecycle.begin()
    }

    fn spawn(&self, work: BoxFuture<'static, ()>) {
        self.runtime().spawn(work);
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
    /// Named by the host; made when absent.
    pub run_id: Option<String>,
    /// The run's.
    pub slots: Option<Slots>,
}

type RunEnded = Result<TurnResult, SharedError>;

/// A run's end, apart from its message's acceptance. Every clone awaits the same end.
#[derive(Clone)]
pub struct Ending(Arc<Answer<RunEnded>>);

impl Future for Ending {
    type Output = Result<TurnResult, ConversationError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut held = Awaited(Arc::clone(&self.0));
        Pin::new(&mut held)
            .poll(cx)
            .map(|ended| ended.map_err(Into::into))
    }
}

/// Where a said message went, once stored. `ended` errs with what a host request threw.
#[derive(Clone)]
pub enum Said {
    /// The working run takes it.
    Joined {
        message: String,
        run_id: String,
        ended: Ending,
    },
    /// It started a run, which works whether or not `ended` is awaited.
    Started {
        message: String,
        run_id: String,
        ended: Ending,
    },
    /// The record held the message. `ended` is absent for a run this conversation is not working.
    Already {
        message: String,
        run_id: Option<String>,
        ended: Option<Ending>,
    },
}

/// What a `say` is answered.
type Placed = Result<Result<Said, ConversationRefusal>, SharedError>;

/// A said message until it is placed.
struct Saying {
    input: MessageInput,
    options: SendOptions,
    placed: Arc<Answer<Placed>>,
}

/// Why a host's own events did not land.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostRefusal {
    Busy,
    Record(ThreadRefusal),
}

/// The record refused an item's events.
#[derive(Debug)]
struct RecordRefused {
    /// By kind, for the message.
    events: String,
    refusal: ThreadRefusal,
}

impl RecordRefused {
    fn of(events: &[ThreadEvent], refusal: ThreadRefusal) -> Self {
        let kinds: Vec<String> = events.iter().map(kind_of).collect();
        Self {
            events: kinds.join(", "),
            refusal,
        }
    }
}

impl fmt::Display for RecordRefused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "The record refused {}: {}.",
            self.events,
            self.refusal.as_str()
        )
    }
}

impl Error for RecordRefused {}

struct WorkingState {
    stopped: Option<StopReason>,
    /// Joined messages no step has taken, oldest first.
    waiting: Vec<String>,
    /// False once the run takes no more messages.
    taking: bool,
    /// The record holds it; false for good if its send was refused.
    begun: bool,
    /// The run's end is decided; a stop changes nothing.
    closed: bool,
}

struct Working {
    id: String,
    /// The message that starts it.
    message: String,
    at: f64,
    /// As they were when it was sent.
    options: Arc<ConversationOptions>,
    stop: CancelToken,
    limit: Option<Deadline>,
    /// Ends at a stop or the deadline.
    signal: CancelToken,
    /// Set once its work ended or was dropped.
    ended: Arc<Answer<RunEnded>>,
    state: Mutex<WorkingState>,
}

impl Working {
    fn state(&self) -> MutexGuard<'_, WorkingState> {
        locked(&self.state)
    }

    /// Takes messages: begun, taking and not stopped.
    fn joinable(&self) -> bool {
        let state = self.state();
        state.begun && state.taking && !self.signal.is_cancelled()
    }

    fn begun(&self) -> Result<(), ConversationRefusal> {
        if self.state().begun {
            Ok(())
        } else {
            Err(ConversationRefusal::NoRun)
        }
    }
}

/// The compaction made between runs.
struct Compaction {
    stop: CancelToken,
    /// Its summary is asked for.
    begun: AtomicBool,
}

/// What holds the conversation, one at a time.
#[derive(Clone)]
enum Activity {
    Run(Arc<Working>),
    Compaction(Arc<Compaction>),
}

impl Activity {
    fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Run(run), Self::Run(held)) => Arc::ptr_eq(run, held),
            (Self::Compaction(made), Self::Compaction(held)) => Arc::ptr_eq(made, held),
            _ => false,
        }
    }
}

/// Hears how an item's events landed.
type Told = Box<dyn FnOnce(&Arc<Inner>, Result<(), ConversationError>) + Send>;

/// An item's events, and who hears how they landed in place of its waiter.
#[derive(Default)]
struct Lands {
    events: Vec<ThreadEvent>,
    told: Option<Told>,
}

impl From<Vec<ThreadEvent>> for Lands {
    fn from(events: Vec<ThreadEvent>) -> Self {
        Self { events, told: None }
    }
}

impl Saying {
    /// Answered with nothing to land.
    fn answered(self, placed: Placed) -> Lands {
        self.placed.set(placed);
        Lands::default()
    }
}

/// An item's events, made at its turn.
type Plan = Box<dyn FnOnce(&Arc<Inner>) -> Result<Lands, ConversationError> + Send>;

/// What the host is sent with no answer owed.
enum Item {
    Plan(Plan),
    /// Events landing back to back.
    Land(VecDeque<ThreadEvent>),
    Tell(LiveFrame),
}

struct Queued {
    ticket: u64,
    item: Item,
    /// What lets go as the item begins.
    ends: Option<Activity>,
    told: Option<Told>,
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
    Plan(Plan),
    Apply(Box<ThreadEvent>),
    Tell(Box<LiveFrame>),
    End(Result<(), ConversationError>),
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
    /// The next run's.
    options: Mutex<Arc<ConversationOptions>>,
    ready: Option<Ready>,
    /// Shared, so a host's call holds no lock.
    thread: Mutex<Arc<Thread>>,
    /// Judges every request's fit. Learns from the steps so far.
    sizer: Mutex<RequestSizer>,
    /// Let go as the item that ends it begins: a host that sees the end can act on it.
    activity: Mutex<Option<Activity>>,
    /// Says that wait for the run or compaction to be let go.
    resting: Mutex<Vec<Saying>>,
    outbox: Mutex<Outbox>,
    waiters: Arc<Waiters>,
    /// Frozen at the last cold point.
    front: Mutex<Option<Arc<Front>>>,
    /// Of the options as they are; made once per change.
    live: Mutex<Option<Arc<Front>>>,
    reloads: AtomicU64,
    reloads_taken: AtomicU64,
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
        reminders: input.reminders,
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
fn closed(inner: &Arc<Inner>, run: &Arc<Working>, outcome: TurnOutcome, held: Held) -> Waiter {
    {
        let mut state = run.state();
        state.taking = false;
        state.closed = true;
    }
    let now = inner.now();
    let events = vec![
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
    ];
    inner.from_run(landing(events), Some(Activity::Run(Arc::clone(run))))
}

/// Change nothing a working run sends.
fn aside(event: &ThreadEvent) -> bool {
    matches!(
        event,
        ThreadEvent::Usage(_)
            | ThreadEvent::Titled(_)
            | ThreadEvent::Configured(_)
            | ThreadEvent::Custom(_)
            | ThreadEvent::Slots(_)
    )
}

/// Events checked whole at their turn, then landing back to back.
fn landing(events: Vec<ThreadEvent>) -> Item {
    Item::Plan(Box::new(move |inner| {
        inner.unbroken()?;
        inner.check(&events)?;
        Ok(events.into())
    }))
}

/// A reserved run's start, as the record takes it.
fn start_events(
    thread: &Thread,
    run: &Working,
    input: MessageInput,
    slots: Option<Slots>,
) -> Vec<ThreadEvent> {
    let (id, at) = (run.id.clone(), run.at);
    vec![
        message_event(&run.message, at, input),
        ThreadEvent::RunStarted(ThreadEventRunStarted {
            id: id.clone(),
            at,
            model: thread.model.clone(),
            effort: thread.effort.clone(),
            source: None,
            slots,
        }),
        bound(&run.message, &id, true),
        ThreadEvent::RunLive(ThreadEventRunLive { run_id: id, at }),
    ]
}

fn checkable(answer: Option<&AnswerSpec>) -> Result<(), ConversationError> {
    let problems = answer.map_or_else(Vec::new, answer_problems);
    if problems.is_empty() {
        return Ok(());
    }
    let listed = problems.join(" ");
    Err(format!("The answer schema cannot be checked. {listed}").into())
}

impl Inner {
    fn thread(&self) -> MutexGuard<'_, Arc<Thread>> {
        locked(&self.thread)
    }

    fn working(&self) -> Option<Arc<Working>> {
        match &*locked(&self.activity) {
            Some(Activity::Run(run)) => Some(Arc::clone(run)),
            _ => None,
        }
    }

    fn outbox(&self) -> MutexGuard<'_, Outbox> {
        locked(&self.outbox)
    }

    fn now(&self) -> f64 {
        self.scheduler.now_ms() as f64
    }

    /// A command after a failed store gets its error.
    fn busy(&self) -> bool {
        self.broken().is_none()
            && (locked(&self.activity).is_some() || working_run(&self.thread()).is_some())
    }

    fn compacting(&self) -> Option<Arc<Compaction>> {
        match &*locked(&self.activity) {
            Some(Activity::Compaction(made)) => Some(Arc::clone(made)),
            _ => None,
        }
    }

    /// False while anything else holds the conversation.
    fn claim(&self, activity: Activity) -> bool {
        let mut held = locked(&self.activity);
        let free = held.is_none();
        if free {
            *held = Some(activity);
        }
        free
    }

    /// Leaves another's hold; the says that waited for it are placed again.
    fn let_go(self: &Arc<Self>, activity: &Activity) {
        let left = locked(&self.activity).take_if(|held| held.is(activity));
        if left.is_some() {
            self.wake();
        }
    }

    /// Queues again every say that waited for a run or compaction to be let go.
    fn wake(self: &Arc<Self>) {
        let resting = std::mem::take(&mut *locked(&self.resting));
        for saying in resting {
            self.say(saying);
        }
    }

    /// Queues a say's placing; its answer is its own.
    fn say(self: &Arc<Self>, saying: Saying) {
        let item = Item::Plan(Box::new(move |inner| Ok(inner.placed(saying))));
        drop(self.queue(item, None));
    }

    /// A run not yet in the record, with its ids made: the run's, then its message's.
    fn reserve(&self, input: &MessageInput, options: &SendOptions) -> Arc<Working> {
        let id = options.run_id.clone().unwrap_or_else(|| self.ids.new_id());
        let message = input.id.clone().unwrap_or_else(|| self.ids.new_id());
        let at = self.now();
        let stop = CancelToken::new();
        let limit = options
            .deadline_ms
            .map(|ms| deadline(&*self.scheduler, ms, &stop));
        let signal = limit
            .as_ref()
            .map_or_else(|| stop.clone(), |limit| limit.token().clone());
        Arc::new(Working {
            id,
            message,
            at,
            options: self.options(),
            stop,
            limit,
            signal,
            ended: Answer::new(),
            state: Mutex::new(WorkingState {
                stopped: None,
                waiting: Vec::new(),
                taking: true,
                begun: false,
                closed: false,
            }),
        })
    }

    /// One queue item: nothing lands between the look and the choice.
    fn placed(self: &Arc<Self>, saying: Saying) -> Lands {
        if let Some(error) = self.broken() {
            return saying.answered(Err(error));
        }
        let thread = Arc::clone(&self.thread());
        let run = self.working();
        let held = known_entries(&thread).find_map(|entry| match entry {
            KnownEntry::Message(held) if Some(&held.id) == saying.input.id.as_ref() => Some(held),
            _ => None,
        });
        if let Some(held) = held {
            let mine = run.filter(|run| held.run_id.as_ref() == Some(&run.id) && run.state().begun);
            return saying.answered(Ok(Ok(Said::Already {
                message: held.id.clone(),
                run_id: held.run_id.clone(),
                ended: mine.map(|run| Ending(Arc::clone(&run.ended))),
            })));
        }
        if let Some(run) = run.filter(|run| run.joinable()) {
            return self.joined(saying, run);
        }
        let elsewhere = working_run(&thread).is_some();
        let run = {
            let mut holds = locked(&self.activity);
            if holds.is_some() {
                // Under the hold's lock, so its letting go finds this say.
                locked(&self.resting).push(saying);
                return Lands::default();
            }
            if elsewhere {
                None
            } else {
                let run = self.reserve(&saying.input, &saying.options);
                *holds = Some(Activity::Run(Arc::clone(&run)));
                Some(run)
            }
        };
        match run {
            Some(run) => self.started(saying, &thread, run),
            None => saying.answered(Ok(Err(ConversationRefusal::Busy))),
        }
    }

    /// The message and its binding land; the run's next step takes it.
    fn joined(&self, saying: Saying, run: Arc<Working>) -> Lands {
        let Saying { input, placed, .. } = saying;
        let message = input.id.clone().unwrap_or_else(|| self.ids.new_id());
        let events = vec![
            message_event(&message, self.now(), input),
            bound(&message, &run.id, false),
        ];
        if let Err(error) = self.check(&events) {
            placed.set(Err(error.into()));
            return Lands::default();
        }
        run.state().waiting.push(message.clone());
        let told: Told = Box::new(move |_, landed| {
            let said = Said::Joined {
                message,
                run_id: run.id.clone(),
                ended: Ending(Arc::clone(&run.ended)),
            };
            placed.set(landed.map(|()| Ok(said)).map_err(SharedError::from));
        });
        Lands {
            events,
            told: Some(told),
        }
    }

    /// A reserved run's start lands; once stored, its work is started. Refused, the hold is let go.
    fn started(self: &Arc<Self>, saying: Saying, thread: &Thread, run: Arc<Working>) -> Lands {
        let Saying {
            input,
            options,
            placed,
        } = saying;
        let events = start_events(thread, &run, input, options.slots);
        let clearing = |inner: &Arc<Self>, run: &Arc<Working>| Clearing {
            inner: Arc::clone(inner),
            run: Arc::clone(run),
        };
        if let Err(error) = self.check(&events) {
            drop(clearing(self, &run));
            placed.set(Err(error.into()));
            return Lands::default();
        }
        run.state().begun = true;
        let answer = options.answer;
        let told: Told = Box::new(move |inner, landed| {
            let clearing = clearing(inner, &run);
            placed.set(landed.map_err(SharedError::from).map(|()| {
                let said = Said::Started {
                    message: run.message.clone(),
                    run_id: run.id.clone(),
                    ended: Ending(Arc::clone(&run.ended)),
                };
                inner.engine.spawn(Box::pin(async move {
                    drop(worked(clearing, answer).await);
                }));
                Ok(said)
            }));
        });
        Lands {
            events,
            told: Some(told),
        }
    }

    /// What a summary is asked with.
    fn summary_deps(&self, signal: &CancelToken, tag: &CallTag) -> SummaryDeps {
        SummaryDeps {
            ask: AskDeps {
                engine: Arc::clone(&self.engine),
                scheduler: Arc::clone(&self.scheduler),
                ids: Arc::clone(&self.ids),
                sizer: None,
            },
            tag: tag.clone(),
            sizer: *locked(&self.sizer),
            signal: signal.clone(),
            ready: None,
            live: None,
        }
    }

    fn options(&self) -> Arc<ConversationOptions> {
        Arc::clone(&locked(&self.options))
    }

    /// The engine's own run or summary works now.
    fn engaged(&self) -> bool {
        let summary = self
            .compacting()
            .is_some_and(|held| held.begun.load(Ordering::Relaxed));
        summary || self.working().is_some_and(|run| run.state().begun)
    }

    /// A failed store's error.
    fn unbroken(&self) -> Result<(), ConversationError> {
        match self.broken() {
            Some(error) => Err(error.into()),
            None => Ok(()),
        }
    }

    /// Refuses the whole batch. One event's landing is its check.
    fn check(&self, events: &[ThreadEvent]) -> Result<(), ConversationError> {
        if events.len() < 2 {
            return Ok(());
        }
        let mut thread = Thread::clone(&self.thread());
        for event in events {
            apply_event(&mut thread, event.clone())
                .map_err(|refusal| RecordRefused::of(events, refusal))?;
        }
        Ok(())
    }

    /// Plans its events at its turn, when the record holds everything queued before it. `decided`
    /// hears whether they land.
    fn command<R: Send + 'static>(
        self: &Arc<Self>,
        plan: impl FnOnce(&Inner) -> Result<Vec<ThreadEvent>, R> + Send + 'static,
        decided: impl FnOnce(&Arc<Inner>, bool) + Send + 'static,
    ) -> BoxFuture<'static, Answered<(), R>> {
        let refused = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&refused);
        let planned = move |inner: &Arc<Inner>| {
            let made = inner.unbroken().and_then(|()| match plan(inner) {
                Ok(events) => inner.check(&events).map(|()| Some(events)),
                Err(refusal) => {
                    *locked(&slot) = Some(refusal);
                    Ok(None)
                }
            });
            decided(inner, matches!(made, Ok(Some(_))));
            made.map(|events| events.unwrap_or_default().into())
        };
        let worked = self.queue(Item::Plan(Box::new(planned)), None);
        Box::pin(async move {
            worked.await?;
            Ok(locked(&refused).take().map_or(Ok(()), Err))
        })
    }

    /// As `command`, for one between runs.
    fn between(
        self: &Arc<Self>,
        plan: impl FnOnce(&Thread) -> Option<ThreadEvent> + Send + 'static,
    ) -> BoxFuture<'static, Answered<()>> {
        self.command(
            move |inner| {
                let thread = inner.thread();
                if working_run(&thread).is_some() {
                    return Err(ConversationRefusal::Busy);
                }
                plan(&thread)
                    .map(|event| vec![event])
                    .ok_or(ConversationRefusal::Nothing)
            },
            |_, _| {},
        )
    }

    /// Queues behind everything queued before; the waiter ends once it was worked.
    fn queue(self: &Arc<Self>, item: Item, ends: Option<Activity>) -> Waiter {
        let mut outbox = self.outbox();
        let ticket = outbox.ticket();
        outbox.queue.push_back(Queued {
            ticket,
            item,
            ends,
            told: None,
        });
        self.waiter(ticket)
    }

    /// Queues what a run made once the queue is empty, after what the run made before it.
    fn from_run(self: &Arc<Self>, item: Item, ends: Option<Activity>) -> Waiter {
        let mut outbox = self.outbox();
        let ticket = outbox.ticket();
        outbox.run_side.push_back(Queued {
            ticket,
            item,
            ends,
            told: None,
        });
        self.waiter(ticket)
    }

    fn waiter(self: &Arc<Self>, ticket: u64) -> Waiter {
        Waiter {
            inner: Arc::clone(self),
            ticket,
            settled: false,
        }
    }

    /// The front item's next move; at rest, the run's next item joins the queue.
    fn next_move(self: &Arc<Self>) -> Move {
        let ends = self
            .outbox()
            .queue
            .front_mut()
            .and_then(|front| front.ends.take());
        if let Some(activity) = ends {
            self.let_go(&activity);
        }
        let mut held = self.outbox();
        let outbox = &mut *held;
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
        match std::mem::replace(&mut front.item, Item::Land(VecDeque::new())) {
            Item::Plan(plan) => Move::Plan(plan),
            Item::Tell(frame) => Move::Tell(Box::new(frame)),
            Item::Land(mut events) => {
                let event = events.pop_front();
                front.item = Item::Land(events);
                match (event, &outbox.broken) {
                    (None, _) => Move::End(Ok(())),
                    (Some(_), Some(error)) => Move::End(Err(error.clone().into())),
                    (Some(event), None) => Move::Apply(Box::new(event)),
                }
            }
        }
    }

    /// Ends the front item; the rest of its events are dropped.
    fn end_front(self: &Arc<Self>, result: Result<(), ConversationError>) {
        let told = {
            let mut outbox = self.outbox();
            let Some(front) = outbox.queue.pop_front() else {
                return;
            };
            let Some(told) = front.told else {
                outbox.finish(front.ticket, result);
                return;
            };
            outbox.detached.remove(&front.ticket);
            told
        };
        told(self, result);
    }

    /// A store failed: nothing more is recorded.
    fn break_off(self: &Arc<Self>, error: ConversationError) {
        let shared = SharedError::from(error);
        self.outbox().broken = Some(shared.clone());
        let held = locked(&self.activity).take_if(|held| match held {
            Activity::Run(_) => true,
            Activity::Compaction(made) => !made.begun.load(Ordering::Relaxed),
        });
        if let Some(Activity::Run(run)) = held {
            run.stop.cancel();
        }
        self.wake();
        self.end_front(Err(shared.into()));
    }

    /// Works the outbox until it is empty or a store is out; a nested call leaves it to the outer one.
    fn work(self: &Arc<Self>) {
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
                    Poll::Ready(Err(error)) => self.break_off(error),
                }
                moved = true;
                continue;
            }
            let next = self.next_move();
            moved |= matches!(next, Move::Again | Move::End(_) | Move::Tell(_));
            match next {
                Move::Rest => break,
                Move::Again => {}
                Move::End(result) => self.end_front(result),
                Move::Tell(frame) => {
                    self.host.live(&frame);
                    self.end_front(Ok(()));
                }
                Move::Plan(plan) => match plan(self) {
                    Ok(lands) => {
                        if let Some(front) = self.outbox().queue.front_mut() {
                            front.item = Item::Land(lands.events.into());
                            front.told = lands.told;
                        }
                    }
                    Err(error) => {
                        self.end_front(Err(error));
                        moved = true;
                    }
                },
                Move::Apply(event) => {
                    let event = *event;
                    let applied = apply_event(Arc::make_mut(&mut self.thread()), event.clone());
                    if let Err(refusal) = applied {
                        let error = RecordRefused::of(std::slice::from_ref(&event), refusal);
                        self.end_front(Err(error.into()));
                        moved = true;
                        continue;
                    }
                    let thread = Arc::clone(&self.thread());
                    let flight = self.host.store(&event, &thread);
                    self.outbox().flight = Some(flight);
                }
            }
        }
        // An item queued meanwhile found the outbox worked.
        let left = {
            let mut outbox = self.outbox();
            outbox.working = false;
            outbox.flight.is_none() && !outbox.quiet()
        };
        if moved || left {
            self.waiters.wake_by_ref();
        }
    }

    /// At rest: nothing queued and nothing the run made waits; a failed store's error once broken.
    fn rest(self: &Arc<Self>, cx: &Context<'_>) -> Option<Result<(), ConversationError>> {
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
    fn all_rest(self: &Arc<Self>, cx: &mut Context<'_>) -> Poll<Result<(), ConversationError>> {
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

/// A say, until it is placed. Dropped, its placing waits for the conversation's next call.
struct Placing {
    inner: Arc<Inner>,
    placed: Arc<Answer<Placed>>,
}

impl Future for Placing {
    type Output = Answered<Said>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        self.inner.waiters.add(cx.waker());
        self.inner.work();
        match self.placed.get() {
            Some(placed) => Poll::Ready(placed.map_err(Into::into)),
            None => Poll::Pending,
        }
    }
}

////////////////////////////////
//  The run's port

/// What a run reads and does through its conversation.
#[derive(Clone)]
pub struct RunPort {
    inner: Arc<Inner>,
    run: Arc<Working>,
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
        &self.run.options
    }

    pub fn held_front(&self) -> Option<Arc<Front>> {
        locked(&self.inner.front).clone()
    }

    /// Front from current host options.
    pub fn live_front(&self) -> Arc<Front> {
        let mut live = locked(&self.inner.live);
        let front = live.get_or_insert_with(|| Arc::new(front_of(&locked(&self.inner.options))));
        Arc::clone(front)
    }

    /// Takes reloads through `seen`.
    pub fn hold_front(&self, front: Arc<Front>, seen: Option<u64>) {
        *locked(&self.inner.front) = Some(front);
        if let Some(seen) = seen {
            self.inner.reloads_taken.store(seen, Ordering::SeqCst);
        }
    }

    /// Newest pending reload.
    pub fn reloading(&self) -> Option<u64> {
        let asked = self.inner.reloads.load(Ordering::SeqCst);
        (asked != self.inner.reloads_taken.load(Ordering::SeqCst)).then_some(asked)
    }

    /// The next request takes the live front.
    pub fn reload(&self) {
        self.inner.reloads.fetch_add(1, Ordering::SeqCst);
    }

    /// The loaded skills among the current options' pinned items, oldest first.
    pub fn skills(&self) -> Vec<PinnedItem> {
        let options = locked(&self.inner.options);
        options
            .pinned
            .iter()
            .flatten()
            .filter(|item| item.skill.is_some())
            .cloned()
            .collect()
    }

    /// Takes those skills' items out of the current options.
    pub fn drop(&self, skills: &[String]) {
        let gone: HashSet<&str> = skills.iter().map(String::as_str).collect();
        let mut live = locked(&self.inner.live);
        let mut options = locked(&self.inner.options);
        let mut next = options.as_ref().clone();
        next.pinned = Some(
            next.pinned
                .iter()
                .flatten()
                .filter(|item| {
                    item.skill
                        .as_deref()
                        .is_none_or(|skill| !gone.contains(skill))
                })
                .cloned()
                .collect(),
        );
        *options = Arc::new(next);
        *live = None;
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
        self.run
            .limit
            .as_ref()
            .and_then(Deadline::ended)
            .map(|ended| match ended {
                LimitEnd::Deadline => CallEnd::Deadline,
                LimitEnd::Caller => CallEnd::Caller,
            })
    }

    /// A copy: what it learns stays apart.
    pub fn sizer(&self) -> RequestSizer {
        *locked(&self.inner.sizer)
    }

    /// What a provider billed for a request this size.
    pub fn observe(&self, measured: &Measured, input_tokens: f64) {
        locked(&self.inner.sizer).observe(measured, input_tokens);
    }

    /// A route refused the request as too long.
    pub fn refused(&self, measured: &Measured, view: Option<&SizedView>) {
        locked(&self.inner.sizer).refused(measured, view);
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
            ..self.inner.summary_deps(self.signal(), &self.options().tag)
        }
    }

    /// The working copy; never held across an await.
    pub fn thread(&self) -> MutexGuard<'_, Arc<Thread>> {
        self.inner.thread()
    }

    /// Queued at rest, after what the run made before it; ends once the host stored the event.
    /// Dropped, it still lands.
    pub fn land(&self, event: ThreadEvent) -> Waiter {
        self.inner.from_run(landing(vec![event]), None)
    }

    /// As `land`, for a frame; ends once shown.
    pub fn tell(&self, frame: LiveFrame) -> Waiter {
        self.inner.from_run(Item::Tell(frame), None)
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
        self.inner.from_run(landing(events), None)
    }

    /// What the final answer must hold.
    pub fn answer(&self) -> Option<&AnswerSpec> {
        self.answer.as_ref()
    }

    /// Records an engine's message after that step, taken at once, as one item.
    pub fn correct(&self, text: String, after: &str) -> Waiter {
        let message = self.new_id();
        let events = vec![
            ThreadEvent::Message(ThreadEventMessage {
                id: message.clone(),
                at: self.now(),
                engine: Some(()),
                text,
                files: None,
                reminders: None,
                slots: None,
            }),
            bound(&message, &self.run.id, false),
            ThreadEvent::MessageTaken(ThreadEventMessageTaken {
                message,
                after: Some(after.to_owned()),
            }),
        ];
        self.inner.from_run(landing(events), None)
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

/// Ends the run's deadline, and the hold and the wait of a run whose work was dropped early.
struct Clearing {
    inner: Arc<Inner>,
    run: Arc<Working>,
}

impl Drop for Clearing {
    fn drop(&mut self) {
        if let Some(limit) = &self.run.limit {
            limit.clear();
        }
        let dropped: ConversationError = "The run's work was dropped before its end.".into();
        self.run.ended.set(Err(dropped.into()));
        self.inner.let_go(&Activity::Run(Arc::clone(&self.run)));
    }
}

/// Works a begun run to its end, for whoever holds that end too.
async fn worked(
    clearing: Clearing,
    answer: Option<AnswerSpec>,
) -> Result<TurnResult, ConversationError> {
    let Clearing { inner, run } = &clearing;
    let ended = work_to_end(inner, run, answer)
        .await
        .map_err(SharedError::from);
    run.ended.set(ended.clone());
    ended.map_err(Into::into)
}

/// Errs with what a host request threw, the run ended failed.
async fn work_to_end(
    inner: &Arc<Inner>,
    run: &Arc<Working>,
    answer: Option<AnswerSpec>,
) -> Result<TurnResult, ConversationError> {
    let port = RunPort {
        inner: Arc::clone(inner),
        run: Arc::clone(run),
        answer,
    };
    let ended = match work_run(&port).await {
        Ok(ended) => ended,
        Err(error) => {
            if inner.broken().is_none() {
                closed(inner, run, TurnOutcome::Failed, Held::default()).await?;
            }
            return Err(error);
        }
    };
    let stopped = {
        let mut state = run.state();
        if run.signal.is_cancelled() {
            let by_deadline = run
                .limit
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
    closed(inner, run, outcome, held.clone()).await?;
    Ok(TurnResult {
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
    })
}

/// Ends the hold of a compaction dropped early or never begun.
struct Compacting {
    inner: Arc<Inner>,
    compaction: Arc<Compaction>,
}

impl Drop for Compacting {
    fn drop(&mut self) {
        let made = Arc::clone(&self.compaction);
        self.inner.let_go(&Activity::Compaction(made));
    }
}

#[derive(Clone)]
pub struct Conversation {
    inner: Arc<Inner>,
}

/// A conversation over a record a host stores.
pub fn open(deps: ConversationDeps) -> Conversation {
    open_sized(deps, RequestSizer::new())
}

/// One that sizes requests from `sizer`, and learns into it.
pub fn open_sized(deps: ConversationDeps, sizer: RequestSizer) -> Conversation {
    Conversation {
        inner: Arc::new(Inner {
            engine: deps.engine,
            host: deps.host,
            scheduler: deps.scheduler,
            ids: deps.ids,
            options: Mutex::new(Arc::new(deps.options)),
            ready: deps.ready,
            thread: Mutex::new(Arc::new(deps.thread)),
            sizer: Mutex::new(sizer),
            activity: Mutex::new(None),
            resting: Mutex::new(Vec::new()),
            outbox: Mutex::new(Outbox::default()),
            waiters: Arc::new(Waiters::default()),
            front: Mutex::new(None),
            live: Mutex::new(None),
            reloads: AtomicU64::new(0),
            reloads_taken: AtomicU64::new(0),
        }),
    }
}

impl Conversation {
    /// The record as the events so far leave it.
    pub fn current(&self) -> Thread {
        Thread::clone(&self.inner.thread())
    }

    /// Rules, pinned items and tools wait for a cold point.
    pub fn use_options(&self, options: ConversationOptions) {
        let mut live = locked(&self.inner.live);
        *locked(&self.inner.options) = Arc::new(options);
        *live = None;
    }

    /// Reload rebuilds the prefix from host options.
    pub fn reload(&self) {
        self.inner.reloads.fetch_add(1, Ordering::SeqCst);
    }

    /// Lands a host's own events, all or none. Between the engine's runs it takes whatever the
    /// record does, a run worked elsewhere included; during one, only what leaves the run alone.
    pub fn apply(&self, events: Vec<ThreadEvent>) -> BoxFuture<'static, Answered<(), HostRefusal>> {
        let landed = self.inner.command(
            move |inner| {
                if inner.engaged() && !events.iter().all(aside) {
                    return Err(HostRefusal::Busy);
                }
                // A result a host lands itself has no room; the ceiling holds it.
                Ok(events
                    .into_iter()
                    .map(|event| match event {
                        ThreadEvent::ToolResult(result) => {
                            ThreadEvent::ToolResult(late_cut(result))
                        }
                        other => other,
                    })
                    .collect())
            },
            |_, _| {},
        );
        Box::pin(async move {
            match landed.await {
                Err(error) => error
                    .downcast::<RecordRefused>()
                    .map(|held| Err(HostRefusal::Record(held.refusal))),
                answered => answered,
            }
        })
    }

    /// Starts a run on a new message and answers how it ended. Dropped, its run stays open.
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
        if let Err(error) = checkable(options.answer.as_ref()) {
            return Box::pin(async move { Err(error) });
        }
        let run = inner.reserve(&input, &options);
        let clearing = Clearing {
            inner: Arc::clone(&inner),
            run: Arc::clone(&run),
        };
        if !inner.claim(Activity::Run(Arc::clone(&run))) {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let (slots, starting) = (options.slots, Arc::clone(&run));
        // One item: a command made while it lands finds the run.
        let first = inner.command(
            move |inner| {
                let thread = inner.thread();
                if working_run(&thread).is_some() {
                    return Err(ConversationRefusal::Busy);
                }
                Ok(start_events(&thread, &run, input, slots))
            },
            move |inner, lands| {
                starting.state().begun = lands;
                if lands {
                    // A say that waited for this run's start can join it now.
                    inner.wake();
                } else {
                    inner.let_go(&Activity::Run(starting));
                }
            },
        );
        Box::pin(async move {
            if let Err(refusal) = first.await? {
                return Ok(Err(refusal));
            }
            worked(clearing, options.answer).await.map(Ok)
        })
    }

    /// Says one message: it joins the working run or starts one. Answers once it is stored.
    pub fn say(
        &self,
        input: MessageInput,
        options: SendOptions,
    ) -> BoxFuture<'static, Answered<Said>> {
        if let Err(error) = checkable(options.answer.as_ref()) {
            return Box::pin(async move { Err(error) });
        }
        let placed = Answer::new();
        self.inner.say(Saying {
            input,
            options,
            placed: Arc::clone(&placed),
        });
        Box::pin(Placing {
            inner: Arc::clone(&self.inner),
            placed,
        })
    }

    /// Adds a message to the working run; the step after the current one sees it.
    pub fn steer(&self, input: MessageInput) -> BoxFuture<'static, Answered<String>> {
        let inner = &self.inner;
        let run = inner.working();
        let Some(run) = run.filter(|run| run.state().taking && !run.signal.is_cancelled()) else {
            return Box::pin(async { Ok(Err(ConversationRefusal::NoRun)) });
        };
        let message = input.id.clone().unwrap_or_else(|| inner.ids.new_id());
        let at = inner.now();
        let (id, joined) = (message.clone(), message.clone());
        let waiting = Arc::clone(&run);
        let landed = inner.command(
            move |_| {
                run.begun()?;
                Ok(vec![
                    message_event(&id, at, input),
                    bound(&id, &run.id, false),
                ])
            },
            move |_, lands| {
                if lands {
                    waiting.state().waiting.push(joined);
                }
            },
        );
        Box::pin(async move { Ok(landed.await?.map(|()| message)) })
    }

    /// Takes back a steered message no step has taken.
    pub fn withdraw(&self, message: &str) -> BoxFuture<'static, Answered<()>> {
        let run = self.inner.working();
        let message = message.to_owned();
        self.inner.command(
            move |_| {
                let run = run.ok_or(ConversationRefusal::Taken)?;
                let mut state = run.state();
                let at = state.waiting.iter().position(|each| *each == message);
                state.waiting.remove(at.ok_or(ConversationRefusal::Taken)?);
                Ok(vec![ThreadEvent::MessageWithdrawn(
                    ThreadEventMessageWithdrawn { message },
                )])
            },
            |_, _| {},
        )
    }

    /// Stops the working run, or a compaction between runs. The call in flight is dropped.
    pub fn interrupt(&self, reason: StopReason) {
        let compacting = self.inner.compacting();
        if let Some(compaction) = compacting {
            compaction.stop.cancel();
        }
        let Some(run) = self.inner.working() else {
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
        let at = self.inner.now();
        let stopping = self.inner.command(
            move |_| {
                run.begun().map(|()| {
                    vec![ThreadEvent::StopRequested(ThreadEventStopRequested {
                        run_id: run.id.clone(),
                        at,
                    })]
                })
            },
            |_, _| {},
        );
        // The run's next landing reports a failed store.
        drop(stopping);
    }

    /// Hides the runs from this message on. The next message deletes them.
    pub fn rewind(
        &self,
        message: &str,
        slots: Option<Slots>,
    ) -> BoxFuture<'static, Answered<String>> {
        let inner = &self.inner;
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let rewind = inner.ids.new_id();
        let (id, at, entry) = (rewind.clone(), inner.now(), message.to_owned());
        let landed = inner.between(move |thread| {
            let runs = rewindable(thread, &entry).filter(|runs| !runs.is_empty())?;
            Some(ThreadEvent::Rewind(ThreadEventRewind {
                id,
                at,
                entry,
                runs,
                slots,
            }))
        });
        Box::pin(async move { Ok(landed.await?.map(|()| rewind)) })
    }

    /// Undoes the latest rewind.
    pub fn redo(&self) -> BoxFuture<'static, Answered<()>> {
        if self.inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        self.inner.between(|thread| {
            let rewind = redoable(thread)?.to_owned();
            Some(ThreadEvent::Redo(ThreadEventRedo { rewind }))
        })
    }

    /// Sends a model a summary of what is above this row. The record keeps its rows. The conversation is busy until then.
    pub fn compact_above(&self, row: &str) -> BoxFuture<'static, Answered<String, Refused>> {
        let inner = Arc::clone(&self.inner);
        if inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy.into())) });
        }
        if let Err(error) = inner.unbroken() {
            return Box::pin(async move { Err(error) });
        }
        let options = inner.options();
        let compaction = Arc::new(Compaction {
            stop: CancelToken::new(),
            begun: AtomicBool::new(false),
        });
        let held = Compacting {
            inner: Arc::clone(&inner),
            compaction: Arc::clone(&compaction),
        };
        if !inner.claim(Activity::Compaction(Arc::clone(&compaction))) {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy.into())) });
        }
        let row = row.to_owned();
        Box::pin(async move {
            let _held = held;
            poll_fn(|cx| inner.rest(cx).map_or(Poll::Pending, Poll::Ready)).await?;
            let thread = Arc::clone(&inner.thread());
            if working_run(&thread).is_some() {
                return Ok(Err(ConversationRefusal::Busy.into()));
            }
            compaction.begun.store(true, Ordering::Relaxed);
            let work = ThroughWork {
                thread: &thread,
                row: &row,
                use_: &options.use_,
                host: &*inner.host,
            };
            let deps = inner.summary_deps(&compaction.stop, &options.tag);
            let Through { rows, end } = summary_through(deps, work).await;
            let summary = inner.ids.new_id();
            let mut landed: VecDeque<ThreadEvent> =
                rows.into_iter().map(ThreadEvent::Usage).collect();
            let answer = match end {
                ThroughEnd::Done {
                    covers: runs,
                    text,
                    spend,
                } => {
                    landed.push_back(ThreadEvent::Summary(ThreadEventSummary {
                        id: summary.clone(),
                        at: inner.now(),
                        run_id: None,
                        text,
                        covers: Coverage {
                            affected_runs: runs.clone(),
                            runs,
                            ..NO_COVER
                        },
                        after: None,
                        tokens: spend.tokens,
                        cost: spend.cost,
                        dropped: None,
                        restored: Vec::new(),
                        retired: Vec::new(),
                    }));
                    Ok(Ok(summary))
                }
                ThroughEnd::Refused(refused) => Ok(Err(*refused)),
                ThroughEnd::Threw(error) => Err(error),
            };
            let ends = Some(Activity::Compaction(compaction));
            inner.queue(Item::Land(landed), ends).await?;
            answer
        })
    }

    /// Undoes the latest `compact_above`, until the next message.
    pub fn uncompact(&self) -> BoxFuture<'static, Answered<()>> {
        if self.inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        self.inner.between(|thread| {
            let summary = uncompactable(thread)?.to_owned();
            Some(ThreadEvent::Uncompact(ThreadEventUncompact { summary }))
        })
    }

    /// Deletes the runs this summary covers.
    pub fn clear_above(&self, summary: &str) -> BoxFuture<'static, Answered<()>> {
        if self.inner.busy() {
            return Box::pin(async { Ok(Err(ConversationRefusal::Busy)) });
        }
        let summary = summary.to_owned();
        self.inner.between(move |thread| {
            clearable(thread, &summary)?;
            Some(ThreadEvent::Clear(ThreadEventClear { summary }))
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
