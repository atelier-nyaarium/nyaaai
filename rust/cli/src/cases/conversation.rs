//! Conversation case harness.

use std::collections::{HashMap, VecDeque};
use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;

use nyaaai_agentic::conversation::ask::{AskDeps, Call, Question, QuestionTools, ask as ask_model};
use nyaaai_agentic::conversation::conversation::{
    Answered, Conversation, ConversationDeps, ConversationEngine, ConversationError,
    ConversationHost, HostRefusal, Said, SendOptions, SharedError, open,
};
use nyaaai_agentic::conversation::tools::answers_itself;
use nyaaai_agentic::engine::{Engine, EngineDeps, KindDeps, compose_engine};
use nyaaai_agentic::thread::apply::apply_events;
use nyaaai_agentic::tools::host::{ToolHost, Unmount};
use nyaaai_agentic::tools::scripted::{
    Script as ToolScript, Scripted as ScriptedRan, scripted_tool,
};
use nyaaai_agentic::tools::tool::{
    Bound, Declared, Envelope, HostOptions, HostPorts, Mount, Ran, Resolved, Thrown,
};
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::fetch::{Fetch, FetchError, FetchRequest, FetchResponse};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::{CountedIds, Ids};
use nyaaai_contract::json::{Record, Value, parse_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{
    CompactionModel, ConversationOptions, ConversationRefusal, LiveFrame, StopReason, ToolAnswer,
    ToolCall, ToolListing,
};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::provider::ProviderEntry;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::time::{Clock, Scheduler};
use nyaaai_testkit::cases::{Outcome, block_on, runtime};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
use nyaaai_testkit::scripted_fetch::{ScriptedChunk, ScriptedEnd, ScriptedExchange, ScriptedFetch};
use nyaaai_testkit::scripted_ports::{
    ScriptedEntryKeys, ScriptedModelRegistry, ScriptedProviderList, ScriptedUsageSink,
};

use super::catalog::convert;
use super::engine::{Hosted, Script, answer_of, rows_of, stubbed_kinds};
use super::shapes::*;
use super::thread::empty;

////////////////////////////////
//  Interfaces & Types

type Made = BoxFuture<'static, Result<ConversationAnswer, ConversationAnswerThrew>>;

#[derive(Debug)]
struct HostFault(ConversationAnswerThrew);

impl Display for HostFault {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "The host failed at {}.", self.0.as_str())
    }
}

impl Error for HostFault {}

struct Minted {
    counted: CountedIds,
    state: Mutex<(u64, String)>,
}

impl Ids for Minted {
    fn new_id(&self) -> String {
        let id = self.counted.new_id();
        let mut state = locked(&self.state);
        state.0 += 1;
        state.1.clone_from(&id);
        id
    }
}

struct Harness {
    trace: Mutex<Vec<ConversationCrossing>>,
    counts: Mutex<HashMap<String, u64>>,
    hooks: Vec<ConversationHook>,
    faults: Vec<ConversationFault>,
    results: Mutex<Vec<Option<ConversationAnswer>>>,
    /// Pending actions in start order.
    pending: Mutex<Vec<Option<BoxFuture<'static, ()>>>>,
    steered: Mutex<Option<String>>,
    summary: Mutex<Option<String>>,
    ids: Arc<Minted>,
    /// Keeps the host alive.
    talk: Mutex<Option<Conversation>>,
    opener: Mutex<Option<Opener>>,
    wheel: Arc<TimerWheel>,
    tools: Tools,
    states: Mutex<VecDeque<Vec<Reminder>>>,
    /// None omits the host method.
    compactor: Option<Option<CompactionModel>>,
}

/// A tool host whose tools answer what their scripts hold.
struct Tools {
    host: ToolHost<String, ()>,
    /// What each tool's handler answers, in order; kept across mounts.
    scripts: Mutex<HashMap<String, ToolScript>>,
    unmount: Mutex<Option<Unmount>>,
}

struct Host(Arc<Harness>);

/// Binds every call, with nothing for its handler.
struct Bind;

type Sent = Box<dyn Fn(&str, Value) + Send + Sync>;

type Opener = Box<dyn Fn(Thread, ConversationOptions) -> Outcome<Conversation> + Send + Sync>;

struct Watched {
    played: Arc<ScriptedFetch>,
    sent: Sent,
}

struct Scripted {
    engine: Arc<Engine>,
    played: Arc<ScriptedFetch>,
}

////////////////////////////////
//  Functions & Helpers

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub(super) fn exchange_of(held: &ConversationReply) -> ScriptedExchange {
    ScriptedExchange {
        status: held.status as u16,
        headers: held.headers.clone(),
        chunks: held
            .chunks
            .iter()
            .map(|text| ScriptedChunk {
                bytes: text.clone().into_bytes(),
                delay_ms: 0,
            })
            .collect(),
        head_ms: 0,
        end: ScriptedEnd::Closed,
        error: None,
    }
}

fn kind_name(value: &Value) -> String {
    value
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn thing_of(crossing: &ConversationCrossing) -> String {
    match crossing {
        ConversationCrossing::Store(held) => format!("store {}", kind_name(&held.event.encode())),
        ConversationCrossing::Tool(held) => format!("tool {}", held.call.tool),
        ConversationCrossing::Live(held) => format!("live {}", kind_name(&held.frame.encode())),
        _ => kind_name(&crossing.encode()),
    }
}

fn thing_when(when: &ConversationWhen) -> (String, u64) {
    match when {
        ConversationWhen::Store(held) => (format!("store {}", held.event), held.nth),
        ConversationWhen::Tool(held) => (format!("tool {}", held.tool), held.nth),
        ConversationWhen::Answered(held) => (format!("answered {}", held.tool), held.nth),
        ConversationWhen::State(held) => ("state".to_owned(), held.nth),
        ConversationWhen::Seen(held) => ("seen".to_owned(), held.nth),
        ConversationWhen::Compactor(held) => ("compactor".to_owned(), held.nth),
        ConversationWhen::Live(held) => (format!("live {}", held.frame), held.nth),
        ConversationWhen::Request(held) => ("request".to_owned(), held.nth),
    }
}

fn refused_fault(fault: &ConversationFault) -> Option<String> {
    let at = match (&fault.when, fault.fault) {
        (ConversationWhen::Live(_), _) => "live",
        (ConversationWhen::Request(_), _) => "request",
        (ConversationWhen::Answered(_), _) => "answered",
        (ConversationWhen::Store(_), ConversationFaultFault::Hang) => "store",
        _ => return None,
    };
    Some(format!("No {} fault at {at}.", fault.fault.as_str()))
}

fn answered<T: Send + 'static>(
    at: ConversationAnswerThrew,
    fault: Option<ConversationFaultFault>,
    value: impl FnOnce() -> Result<T, ConversationError>,
) -> BoxFuture<'static, Result<T, ConversationError>> {
    answered_later(at, fault, || {
        let held = value();
        Box::pin(async move { held })
    })
}

/// As `answered`, with a value that comes later.
fn answered_later<T: Send + 'static>(
    at: ConversationAnswerThrew,
    fault: Option<ConversationFaultFault>,
    value: impl FnOnce() -> BoxFuture<'static, Result<T, ConversationError>>,
) -> BoxFuture<'static, Result<T, ConversationError>> {
    match fault {
        Some(ConversationFaultFault::Throw | ConversationFaultFault::Reject) => {
            Box::pin(async move { Err(Box::new(HostFault(at)) as ConversationError) })
        }
        Some(ConversationFaultFault::Hang) => Box::pin(std::future::pending()),
        None => value(),
    }
}

fn scripted_of(answer: &ConversationScripted) -> ScriptedRan {
    let ran = match answer.clone() {
        ConversationScripted::Throw(held) => {
            return ScriptedRan::Throws(held.message);
        }
        ConversationScripted::Failure(held) => Ran::Failure {
            error: held.error,
            effect: held.effect,
            slots: held.slots,
        },
        ConversationScripted::Value(held) => Ran::Value {
            value: held.value,
            effect: held.effect,
            note: held.note,
            slots: held.slots,
        },
    };
    ScriptedRan::Ran(Box::new(ran))
}

/// Any output; read-only where the engine may run it again.
fn declared(listing: &ToolListing) -> Declared {
    let again = listing.restores.is_some() || listing.pinned.is_some();
    Declared {
        listing: listing.clone(),
        output_schema: Record::new(),
        read_only: again.then_some(()),
        slots: None,
    }
}

impl HostPorts<String, ()> for Bind {
    fn resolve(
        &self,
        _envelope: &Envelope<String>,
    ) -> BoxFuture<'static, Result<Resolved<()>, Thrown>> {
        Box::pin(async {
            Ok(Resolved::Bound(Bound {
                context: (),
                cancel: None,
                release: None,
            }))
        })
    }
}

fn threw_of(error: &ConversationError) -> ConversationAnswerThrew {
    let held: &(dyn Error + 'static) = match error.downcast_ref::<SharedError>() {
        Some(shared) => shared.inner(),
        None => error.as_ref(),
    };
    held.downcast_ref::<HostFault>()
        .map_or(ConversationAnswerThrew::Other, |fault| fault.0)
}

fn action_of(action: &ConversationAction) -> ConversationAnswerAction {
    match action {
        ConversationAction::Send(_) => ConversationAnswerAction::Send,
        ConversationAction::Apply(_) => ConversationAnswerAction::Apply,
        ConversationAction::Use(_) => ConversationAnswerAction::Use,
        ConversationAction::Reload(_) => ConversationAnswerAction::Reload,
        ConversationAction::Reopen(_) => ConversationAnswerAction::Reopen,
        ConversationAction::Interrupt(_) => ConversationAnswerAction::Interrupt,
        ConversationAction::Steer(_) => ConversationAnswerAction::Steer,
        ConversationAction::Say(_) => ConversationAnswerAction::Say,
        ConversationAction::Withdraw(_) => ConversationAnswerAction::Withdraw,
        ConversationAction::Advance(_) => ConversationAnswerAction::Advance,
        ConversationAction::Rewind(_) => ConversationAnswerAction::Rewind,
        ConversationAction::Redo(_) => ConversationAnswerAction::Redo,
        ConversationAction::CompactAbove(_) => ConversationAnswerAction::CompactAbove,
        ConversationAction::Uncompact(_) => ConversationAnswerAction::Uncompact,
        ConversationAction::ClearAbove(_) => ConversationAnswerAction::ClearAbove,
        ConversationAction::Branch(_) => ConversationAnswerAction::Branch,
    }
}

fn answer(action: ConversationAnswerAction) -> ConversationAnswer {
    ConversationAnswer {
        action,
        result: None,
        message: None,
        delivery: None,
        run_id: None,
        id: None,
        branch: None,
        refusal: None,
        record_refusal: None,
        notice: None,
        now_ms: None,
        threw: None,
    }
}

fn ready(held: ConversationAnswer) -> Made {
    Box::pin(async move { Ok(held) })
}

fn settled<T: Send + 'static>(
    action: ConversationAnswerAction,
    out: BoxFuture<'static, Answered<T>>,
    fill: impl FnOnce(T, ConversationAnswer) -> ConversationAnswer + Send + 'static,
) -> Made {
    Box::pin(async move {
        match out.await {
            Ok(Ok(value)) => Ok(fill(value, answer(action))),
            Ok(Err(refusal)) => Ok(ConversationAnswer {
                refusal: Some(refusal),
                ..answer(action)
            }),
            Err(error) => Err(threw_of(&error)),
        }
    })
}

/// A started run's end is part of the answer.
fn said_of(out: BoxFuture<'static, Answered<Said>>) -> Made {
    let kind = ConversationAnswerAction::Say;
    Box::pin(async move {
        let said = match out.await.map_err(|error| threw_of(&error))? {
            Ok(said) => said,
            Err(refusal) => {
                return Ok(ConversationAnswer {
                    refusal: Some(refusal),
                    ..answer(kind)
                });
            }
        };
        let (delivery, message, run_id, ended) = match said {
            Said::Joined {
                message, run_id, ..
            } => (
                ConversationAnswerDelivery::Joined,
                message,
                Some(run_id),
                None,
            ),
            Said::Started {
                message,
                run_id,
                ended,
            } => (
                ConversationAnswerDelivery::Started,
                message,
                Some(run_id),
                Some(ended),
            ),
            Said::Already {
                message, run_id, ..
            } => (ConversationAnswerDelivery::Already, message, run_id, None),
        };
        let result = match ended {
            Some(ended) => Some(ended.await.map_err(|error| threw_of(&error))?),
            None => None,
        };
        Ok(ConversationAnswer {
            result,
            message: Some(message),
            delivery: Some(delivery),
            run_id,
            ..answer(kind)
        })
    })
}

impl Tools {
    fn new(answers: &Record<Vec<ConversationScripted>>) -> Self {
        let scripts = answers
            .iter()
            .map(|(name, each)| {
                let script: VecDeque<ScriptedRan> = each.iter().map(scripted_of).collect();
                (name.to_owned(), Arc::new(Mutex::new(script)))
            })
            .collect();
        Self {
            host: ToolHost::new(HostOptions {
                ports: Arc::new(Bind),
                max_input_bytes: None,
                on_change: None,
            }),
            scripts: Mutex::new(scripts),
            unmount: Mutex::default(),
        }
    }

    fn script_of(&self, name: &str) -> ToolScript {
        Arc::clone(locked(&self.scripts).entry(name.to_owned()).or_default())
    }

    /// The host holds what `listings` names.
    fn mount(&self, listings: &[ToolListing]) -> Outcome<()> {
        if let Some(unmount) = locked(&self.unmount).take() {
            unmount.unmount();
        }
        let (answered, handled): (Vec<&ToolListing>, Vec<&ToolListing>) =
            listings.iter().partition(|listing| answers_itself(listing));
        let tools = handled
            .into_iter()
            .map(|listing| scripted_tool(declared(listing), self.script_of(&listing.name), None))
            .collect();
        let made = self.host.mount(Mount {
            source: "case".to_owned(),
            tools,
            answered: answered.into_iter().cloned().collect(),
            read_only: false,
        });
        match made {
            Ok(unmount) => {
                *locked(&self.unmount) = Some(unmount);
                Ok(())
            }
            Err(problems) => {
                let named: Vec<String> = problems
                    .iter()
                    .map(|problem| format!("{} {}", problem.tool, problem.code.as_str()))
                    .collect();
                Err(format!(
                    "The case's tools do not mount: {}.",
                    named.join(", ")
                ))
            }
        }
    }
}

impl Harness {
    fn talk(&self) -> Option<Conversation> {
        locked(&self.talk).clone()
    }

    fn begin(self: &Arc<Self>, action: ConversationAction) -> usize {
        let place = {
            let mut results = locked(&self.results);
            results.push(None);
            results.len() - 1
        };
        let kind = action_of(&action);
        let made = match self.talk() {
            None => Box::pin(async { Err(ConversationAnswerThrew::Other) }),
            Some(talk) => self.made(&talk, action),
        };
        let harness = Arc::clone(self);
        let settled = Box::pin(async move {
            let held = made.await.unwrap_or_else(|threw| ConversationAnswer {
                threw: Some(threw),
                ..answer(kind)
            });
            locked(&harness.results)[place] = Some(held);
        });
        locked(&self.pending).push(Some(settled));
        place
    }

    fn made(self: &Arc<Self>, talk: &Conversation, action: ConversationAction) -> Made {
        let kind = action_of(&action);
        match action {
            ConversationAction::Send(held) => settled(
                kind,
                talk.send(
                    held.message,
                    SendOptions {
                        deadline_ms: held.deadline_ms.map(|ms| ms as i64),
                        answer: held.answer,
                        run_id: held.run_id,
                        slots: held.slots,
                    },
                ),
                |result, done| ConversationAnswer {
                    result: Some(result),
                    ..done
                },
            ),
            ConversationAction::Apply(held) => {
                let out = talk.apply(held.events);
                Box::pin(async move {
                    match out.await {
                        Ok(Ok(())) => Ok(answer(kind)),
                        Ok(Err(HostRefusal::Busy)) => Ok(ConversationAnswer {
                            refusal: Some(ConversationRefusal::Busy),
                            ..answer(kind)
                        }),
                        Ok(Err(HostRefusal::Record(refusal))) => Ok(ConversationAnswer {
                            record_refusal: Some(refusal),
                            ..answer(kind)
                        }),
                        Err(error) => Err(threw_of(&error)),
                    }
                })
            }
            ConversationAction::Use(held) => {
                if self.tools.mount(&held.options.tools).is_err() {
                    return Box::pin(async { Err(ConversationAnswerThrew::Other) });
                }
                talk.use_options(held.options);
                ready(answer(kind))
            }
            ConversationAction::Reload(_) => {
                talk.reload();
                ready(answer(kind))
            }
            ConversationAction::Reopen(held) => {
                let opened = locked(&self.opener)
                    .as_ref()
                    .map(|open| open(talk.current(), held.options))
                    .transpose();
                let Ok(opened) = opened else {
                    return Box::pin(async { Err(ConversationAnswerThrew::Other) });
                };
                *locked(&self.talk) = opened;
                ready(answer(kind))
            }
            ConversationAction::Steer(held) => {
                let before = locked(&self.ids.state).0;
                let steer = talk.steer(held.message);
                let state = locked(&self.ids.state);
                if state.0 > before {
                    *locked(&self.steered) = Some(state.1.clone());
                }
                settled(kind, steer, |message, done| ConversationAnswer {
                    message: Some(message),
                    ..done
                })
            }
            ConversationAction::Say(held) => {
                said_of(talk.say(held.message, SendOptions::default()))
            }
            ConversationAction::Withdraw(_) => {
                let steered = locked(&self.steered).clone().unwrap_or_default();
                settled(kind, talk.withdraw(&steered), |(), done| done)
            }
            ConversationAction::Interrupt(held) => {
                talk.interrupt(match held.reason {
                    ConversationActionInterruptReason::Person => StopReason::Person,
                    ConversationActionInterruptReason::Deadline => StopReason::Deadline,
                });
                ready(answer(kind))
            }
            ConversationAction::Advance(held) => {
                self.wheel.advance(held.ms as i64);
                ready(ConversationAnswer {
                    now_ms: Some(self.wheel.now_ms()),
                    ..answer(kind)
                })
            }
            ConversationAction::Rewind(held) => {
                settled(kind, talk.rewind(&held.message, held.slots), |id, done| {
                    ConversationAnswer {
                        id: Some(id),
                        ..done
                    }
                })
            }
            ConversationAction::Redo(_) => settled(kind, talk.redo(), |(), done| done),
            ConversationAction::CompactAbove(held) => {
                let harness = Arc::clone(self);
                let out = talk.compact_above(&held.row);
                Box::pin(async move {
                    match out.await {
                        Ok(Ok(summary)) => {
                            *locked(&harness.summary) = Some(summary.clone());
                            Ok(ConversationAnswer {
                                id: Some(summary),
                                ..answer(kind)
                            })
                        }
                        Ok(Err(refused)) => Ok(ConversationAnswer {
                            refusal: Some(refused.refusal),
                            notice: refused.notice.map(|held| held.kind.as_str().to_owned()),
                            ..answer(kind)
                        }),
                        Err(error) => Err(threw_of(&error)),
                    }
                })
            }
            ConversationAction::Uncompact(_) => settled(kind, talk.uncompact(), |(), done| done),
            ConversationAction::ClearAbove(_) => {
                let summary = locked(&self.summary).clone().unwrap_or_default();
                settled(kind, talk.clear_above(&summary), |(), done| done)
            }
            ConversationAction::Branch(held) => match talk.branch(&held.through) {
                Ok(thread) => ready(ConversationAnswer {
                    branch: Some(thread),
                    ..answer(kind)
                }),
                Err(refusal) => ready(ConversationAnswer {
                    refusal: Some(refusal),
                    ..answer(kind)
                }),
            },
        }
    }

    /// Counts a moment and starts its hooks.
    fn heard(self: &Arc<Self>, thing: String) -> (String, u64) {
        let nth = {
            let mut counts = locked(&self.counts);
            let count = counts.entry(thing.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let at = (thing, nth);
        for hook in &self.hooks {
            if thing_when(&hook.when) == at {
                self.begin(hook.do_.clone());
            }
        }
        at
    }

    fn cross(self: &Arc<Self>, crossing: ConversationCrossing) -> Option<ConversationFaultFault> {
        let thing = thing_of(&crossing);
        locked(&self.trace).push(crossing);
        let at = self.heard(thing);
        self.faults
            .iter()
            .find(|held| thing_when(&held.when) == at)
            .map(|held| held.fault)
    }

    async fn settle(&self, until: Option<usize>) {
        poll_fn(|cx| {
            let mut at = 0;
            loop {
                let next = {
                    let mut pending = locked(&self.pending);
                    if at >= pending.len() {
                        break;
                    }
                    pending[at].take()
                };
                if let Some(mut held) = next
                    && held.as_mut().poll(cx).is_pending()
                {
                    locked(&self.pending)[at] = Some(held);
                }
                at += 1;
            }
            let done = match until {
                Some(place) => locked(&self.results)[place].is_some(),
                None => locked(&self.pending).iter().all(Option::is_none),
            };
            if done { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}

impl ConversationHost for Host {
    fn store(
        &self,
        event: &ThreadEvent,
        _thread: &Thread,
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        let fault = self
            .0
            .cross(ConversationCrossing::Store(ConversationCrossingStore {
                event: event.clone(),
            }));
        answered(ConversationAnswerThrew::Store, fault, || Ok(()))
    }

    fn state(&self, run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> {
        let fault = self
            .0
            .cross(ConversationCrossing::State(ConversationCrossingState {
                run_id: run_id.to_owned(),
            }));
        answered(ConversationAnswerThrew::State, fault, || {
            Ok(locked(&self.0.states).pop_front().unwrap_or_default())
        })
    }

    fn call(
        &self,
        call: &ToolCall,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>> {
        let fault = self
            .0
            .cross(ConversationCrossing::Tool(ConversationCrossingTool {
                call: call.clone(),
            }));
        answered_later(ConversationAnswerThrew::Tool, fault, || {
            let answering = self.0.tools.host.answer(call.run_id.clone(), call, cancel);
            let harness = Arc::clone(&self.0);
            let thing = format!("answered {}", call.tool);
            Box::pin(async move {
                let answer = answering.await;
                harness.heard(thing);
                Ok(answer)
            })
        })
    }

    fn seen(
        &self,
        run_id: &str,
        files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        let fault = self
            .0
            .cross(ConversationCrossing::Seen(ConversationCrossingSeen {
                run_id: run_id.to_owned(),
                files: files.to_vec(),
            }));
        answered(ConversationAnswerThrew::Seen, fault, || Ok(()))
    }

    fn compactor(&self) -> BoxFuture<'static, Result<Option<CompactionModel>, ConversationError>> {
        let Some(model) = self.0.compactor.clone() else {
            return Box::pin(async { Ok(None) });
        };
        let fault = self.0.cross(ConversationCrossing::Compactor(
            ConversationCrossingCompactor {},
        ));
        answered(ConversationAnswerThrew::Compactor, fault, || Ok(model))
    }

    fn live(&self, frame: &LiveFrame) {
        self.0
            .cross(ConversationCrossing::Live(ConversationCrossingLive {
                frame: frame.clone(),
            }));
    }
}

impl Fetch for Watched {
    fn fetch(
        &self,
        request: FetchRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, Result<FetchResponse, FetchError>> {
        let body = request.body.as_deref().map_or(Value::Null, |body| {
            parse_json(body).unwrap_or_else(|| Value::from(body))
        });
        (self.sent)(&request.url, body);
        self.played.fetch(request, cancel)
    }
}

impl Scripted {
    fn new<K: Shape>(
        entries: &[ProviderEntry],
        keys: &Record<K>,
        rows: &[String],
        hosted: Hosted,
        exchanges: &[ConversationReply],
        scheduler: &Arc<FakeScheduler>,
        sent: Sent,
    ) -> Outcome<Self> {
        let played = Arc::new(ScriptedFetch::new(
            exchanges.iter().map(exchange_of).collect(),
            Arc::clone(scheduler),
        ));
        let held_keys = Arc::new(ScriptedEntryKeys::new());
        for (id, held) in keys.iter() {
            let entry = entries.iter().find(|each| each.id == id);
            held_keys.set(id, answer_of(&convert(held)?, entry));
        }
        let registry = Arc::new(ScriptedModelRegistry::empty());
        registry.set_rows(rows_of(rows)?);
        let script = Script::new(&registry, hosted);
        let host = KindDeps {
            runtime: runtime(),
            fetch: Arc::new(Watched {
                played: Arc::clone(&played),
                sent,
            }),
            // The engine uses its scheduler.
            scheduler: Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0)))),
            log: Arc::new(|_| {}),
            user_agent: "cases/1.0".to_owned(),
            base_url: None,
            budgets: None,
        };
        let engine = Arc::new(compose_engine(
            EngineDeps {
                runtime: runtime(),
                list: Arc::new(ScriptedProviderList::new(entries.to_vec())),
                keys: held_keys,
                registry,
                usage: Arc::new(ScriptedUsageSink::new()),
                scheduler: scheduler.clone(),
                kind_deps: Arc::new(move |_| host.clone()),
                zdr_only: Arc::new(|| true),
                kinds: Some(stubbed_kinds(&script)),
                retry: None,
                budgets: Vec::new(),
            },
            &CountedIds::new("gate-"),
        )?);
        Ok(Self { engine, played })
    }

    fn close(&self) -> Outcome<()> {
        self.engine.dispose();
        if self.played.waited() > 0 {
            return Err("two requests reached the network at once".to_owned());
        }
        Ok(())
    }
}

////////////////////////////////
//  Cases

pub fn ask(input: ConversationAskInput) -> Outcome<ConversationAskResult> {
    block_on(asked(input))?
}

async fn asked(input: ConversationAskInput) -> Outcome<ConversationAskResult> {
    let wheel = Arc::new(TimerWheel::new(input.start_ms));
    let scheduler = Arc::new(FakeScheduler::new(wheel));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let told = Arc::clone(&requests);
    let scripted = Scripted::new(
        &input.entries,
        &input.keys,
        &input.rows,
        Hosted {
            prompt_limits: input.prompt_limits.unwrap_or_default(),
            prompt_tiers: input.prompt_tiers.unwrap_or_default(),
            output_limits: input.output_limits.unwrap_or_default(),
            apis: input.apis.unwrap_or_default(),
        },
        &input.exchanges,
        &scheduler,
        Box::new(move |_, body| locked(&told).push(body)),
    )?;
    let question = input.question;
    let tools = match question.tools {
        None => None,
        Some(held) => {
            let host = Tools::new(&held.answers);
            host.mount(&held.listings)?;
            let call: Call = Arc::new(move |call, cancel| {
                let answering = host.host.answer(call.run_id.clone(), call, cancel);
                Box::pin(async move { Ok(answering.await) })
            });
            Some(QuestionTools {
                listings: held.listings,
                call,
                state: None,
                seen: None,
            })
        }
    };
    let asked = ask_model(
        AskDeps {
            engine: Arc::clone(&scripted.engine) as Arc<dyn ConversationEngine>,
            scheduler,
            ids: Arc::new(CountedIds::new(&input.id_prefix)),
            sizer: None,
        },
        Question {
            model: question.model,
            effort: question.effort,
            use_: question.use_,
            tag: question.tag,
            system: question.system,
            engine: question.engine.is_some(),
            mode: question.mode,
            pinned: question.pinned,
            text: question.text,
            tools,
            step_cap: question.step_cap,
            run_id: question.run_id,
            slots: question.slots,
            answer: question.answer,
            deadline_ms: question.deadline_ms.map(|ms| ms as i64),
            signal: None,
            ready: None,
            live: None,
        },
    )
    .await
    .map_err(|error| error.to_string())?;
    scripted.close()?;
    let requests = std::mem::take(&mut *locked(&requests));
    Ok(ConversationAskResult {
        requests,
        result: asked.result,
        thread: asked.thread,
        text: asked.text,
        spent: asked.spent,
    })
}

pub fn run(input: ConversationRunInput) -> Outcome<ConversationRunResult> {
    block_on(play(input))?
}

async fn play(input: ConversationRunInput) -> Outcome<ConversationRunResult> {
    let wheel = Arc::new(TimerWheel::new(input.start_ms));
    let scheduler = Arc::new(FakeScheduler::new(Arc::clone(&wheel)));

    let mut start = empty();
    start.id.clone_from(&input.thread.id);
    start.model.clone_from(&input.thread.model);
    start.effort.clone_from(&input.thread.effort);
    apply_events(&mut start, input.thread.events.clone())
        .map_err(|refusal| format!("The start record refused: {}.", refusal.as_str()))?;

    let faults = input.faults.clone().unwrap_or_default();
    if let Some(refused) = faults.iter().find_map(refused_fault) {
        return Err(refused);
    }

    let harness = Arc::new(Harness {
        trace: Mutex::default(),
        counts: Mutex::default(),
        hooks: input.hooks.clone(),
        faults,
        results: Mutex::default(),
        pending: Mutex::default(),
        steered: Mutex::default(),
        summary: Mutex::default(),
        ids: Arc::new(Minted {
            counted: CountedIds::new(&input.id_prefix),
            state: Mutex::default(),
        }),
        talk: Mutex::default(),
        opener: Mutex::default(),
        wheel: Arc::clone(&wheel),
        tools: Tools::new(&input.host.answers),
        states: Mutex::new(input.host.states.iter().cloned().collect()),
        compactor: input.host.compactor.clone(),
    });

    let told = Arc::clone(&harness);
    let scripted = Scripted::new(
        &input.entries,
        &input.keys,
        &input.rows,
        Hosted {
            prompt_limits: input.prompt_limits.clone().unwrap_or_default(),
            prompt_tiers: input.prompt_tiers.clone().unwrap_or_default(),
            output_limits: input.output_limits.clone().unwrap_or_default(),
            apis: input.apis.clone().unwrap_or_default(),
        },
        &input.exchanges,
        &scheduler,
        Box::new(move |url, body| {
            told.cross(ConversationCrossing::Request(ConversationCrossingRequest {
                url: url.to_owned(),
                body,
            }));
        }),
    )?;

    let opener: Opener = {
        let engine = Arc::clone(&scripted.engine);
        let harness = Arc::clone(&harness);
        Box::new(move |thread, options| {
            harness.tools.mount(&options.tools)?;
            Ok(open(ConversationDeps {
                engine: Arc::clone(&engine) as Arc<dyn ConversationEngine>,
                host: Arc::new(Host(Arc::clone(&harness))),
                scheduler: Arc::clone(&scheduler) as Arc<dyn Scheduler>,
                ids: Arc::clone(&harness.ids) as Arc<dyn Ids + Send + Sync>,
                thread,
                options,
                ready: None,
            }))
        })
    };
    *locked(&harness.talk) = Some(opener(start, input.options.clone())?);
    *locked(&harness.opener) = Some(opener);

    for step in &input.steps {
        let place = harness.begin(step.clone());
        harness.settle(Some(place)).await;
    }
    harness.settle(None).await;
    let talk = locked(&harness.talk)
        .take()
        .ok_or_else(|| "No conversation at the end.".to_owned())?;
    *locked(&harness.opener) = None;
    scripted.close()?;
    let trace = std::mem::take(&mut *locked(&harness.trace));
    let results = std::mem::take(&mut *locked(&harness.results))
        .into_iter()
        .map(|held| held.ok_or_else(|| "An action never settled.".to_owned()))
        .collect::<Outcome<Vec<_>>>()?;
    Ok(ConversationRunResult {
        trace,
        results,
        thread: talk.current(),
    })
}
