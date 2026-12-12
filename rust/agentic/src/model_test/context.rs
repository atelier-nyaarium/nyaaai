//! Model test run context.

use std::sync::{Arc, Mutex};

use nyaaai_contract::cancel::{CancelListener, CancelToken};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{
    AnswerSpec, ConversationOptions, MessageInput, StopReason, ToolAnswer, ToolCall, TurnResult,
};
use nyaaai_contract::shapes::health::{ErrorStatus, Notice};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::{CacheMode, ModelRow, ModelUse, ModelView};
use nyaaai_contract::shapes::provider::NoticeKind;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::step::Effort;
use nyaaai_contract::shapes::thread::{Entry, KnownEntry, StepEntry, StepPart, Thread};
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::text::head_of;

use super::prompts::tester_system;
use super::runner::{RunnerContext, locked};
use super::types::{ModelTestDeps, ModelTestRun, TalkTools, TestError, TestState};
use crate::conversation::conversation::{
    ConversationDeps, ConversationEngine, ConversationError, ConversationHost, SendOptions, open,
};
use crate::lifecycle::lifecycle::{LifecycleDeps, RequestLifecycle, RunRoute};
use crate::models::uses::CHAT;
use crate::provider::kind::Pins;
use crate::provider::resolver::{Catalog, Planned, ServedByDeps, served_by};
use crate::thread::entries::{empty_thread, entry_run, step_calls};
use crate::thread::kind_rules::rules_of_known;

////////////////////////////////
//  Interfaces & Types

/// A turn's end as the model's doing; run-ending ends err instead.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    Done,
    Capped,
    Notice(Notice),
}

pub struct Turn {
    pub outcome: Ended,
    /// This turn's steps.
    pub steps: Vec<StepEntry>,
    /// Checked against the schema sent.
    pub answer: Option<Value>,
}

#[derive(Default)]
pub struct TalkOptions {
    pub tools: Option<Arc<dyn TalkTools>>,
    pub effort: Option<Effort>,
    pub cache: Option<CacheMode>,
    /// Chat by default.
    pub use_: Option<ModelUse>,
    pub step_cap: Option<u64>,
}

#[derive(Default)]
pub struct Asked {
    pub state: Option<String>,
    pub answer: Option<AnswerSpec>,
    pub deadline_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HarnessCall {
    pub name: String,
    pub ok: bool,
}

/// The tools and the calls they saw.
pub type Harnessed = (Arc<dyn TalkTools>, Arc<Mutex<Vec<HarnessCall>>>);

/// One unsaved conversation.
pub struct Talk {
    conversation: crate::conversation::conversation::Conversation,
    state: Arc<Mutex<Option<String>>>,
    ctx: Arc<ModelTestContext>,
}

pub struct ModelTestContext {
    pub runner: RunnerContext,
    pub id: String,
    pub row: ModelRow,
    /// The Chat view.
    pub view: ModelView,
    /// The model offers high effort.
    pub reasons: bool,
    /// Two zero-retention hosts to alternate; empty when fewer serve it.
    pub hop: Vec<String>,
    pub d: ModelTestDeps,
    /// Absent where the kind does not route across hosts.
    pub pins: Option<Arc<dyn Pins>>,
    lifecycle: RequestLifecycle,
}

/// The tester's engine: one entry, its codecs pinned when it hops.
struct TesterEngine {
    served: ServedByDeps,
    pins: Option<Arc<dyn Pins>>,
    lifecycle: RequestLifecycle,
}

struct TesterCatalog {
    id: String,
    row: ModelRow,
    cache: CacheMode,
    ctx: Arc<ModelTestContext>,
}

struct TalkHost {
    state: Arc<Mutex<Option<String>>>,
    tools: Option<Arc<dyn TalkTools>>,
}

/// Counts each call and logs a refused one.
struct Harness {
    held: Arc<dyn TalkTools>,
    calls: Arc<Mutex<Vec<HarnessCall>>>,
    log: Arc<dyn Fn(&str) + Send + Sync>,
}

////////////////////////////////
//  Constants

/// Runs per check.
pub const RUNS: u64 = 3;

const TURN_MS: i64 = 300_000;

/// A looping model fails its check.
const MAX_STEPS: u64 = 8;

////////////////////////////////
//  Functions & Helpers

/// A wrong record is permanent, so only the model's failures score.
fn model_owns(kind: NoticeKind) -> bool {
    matches!(
        kind,
        NoticeKind::Refused | NoticeKind::BadRequest | NoticeKind::OutputCut
    )
}

/// The model's doing: its kind says so, or replies stayed empty.
pub fn models_notice(notice: &Notice) -> bool {
    model_owns(notice.kind)
        || matches!(&notice.status, Some(ErrorStatus::Text(text)) if text == "empty")
}

pub fn text_of(step: Option<&StepEntry>) -> String {
    step.map(|held| {
        held.parts
            .iter()
            .filter_map(|part| match part {
                StepPart::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect()
    })
    .unwrap_or_default()
}

pub fn reasoned(step: &StepEntry) -> bool {
    step.parts
        .iter()
        .any(|part| matches!(part, StepPart::Thought(_)))
}

/// UTF-16 units, as a string's length reads.
fn length_of(text: &str) -> usize {
    text.encode_utf16().count()
}

fn cancelled() -> TestError {
    TestError::Message("cancelled".to_owned())
}

fn cost_of(entry: &KnownEntry) -> Option<&nyaaai_contract::shapes::usage::Cost> {
    match entry {
        KnownEntry::Step(held) => held.cost.as_ref(),
        KnownEntry::Usage(held) => held.cost.as_ref(),
        KnownEntry::Summary(held) => held.cost.as_ref(),
        _ => None,
    }
}

impl ConversationEngine for TesterEngine {
    fn routes<'a>(&'a self, model: &'a str, use_: &'a ModelUse) -> BoxFuture<'a, Planned> {
        Box::pin(async move {
            let mut routes = served_by(&self.served, model, use_).await;
            if let Some(pins) = &self.pins {
                routes.candidates = routes
                    .candidates
                    .into_iter()
                    .map(|mut candidate| {
                        let codec = candidate.codec;
                        candidate.codec = pins.wrap(codec);
                        candidate
                    })
                    .collect();
            }
            Planned::Routes(routes)
        })
    }

    fn begin(&self) -> RunRoute {
        self.lifecycle.begin()
    }

    fn spawn(&self, work: BoxFuture<'static, ()>) {
        self.served.deps.runtime.spawn(work);
    }
}

impl Catalog for TesterCatalog {
    fn view<'a>(&'a self, key: &'a str, use_: ModelUse) -> BoxFuture<'a, Option<ModelView>> {
        Box::pin(async move {
            if key != self.id {
                return None;
            }
            let mut joined = self
                .ctx
                .d
                .tester
                .view(&self.row, use_, &self.ctx.runner.cancel)
                .await
                .ok()?;
            joined.row.cache = self.cache;
            joined.cache = Some(self.cache);
            Some(joined)
        })
    }
}

impl ConversationHost for TalkHost {
    fn store(
        &self,
        _event: &ThreadEvent,
        _thread: &Thread,
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(async { Ok(()) })
    }

    fn state(&self, _run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> {
        let state = locked(&self.state).clone();
        Box::pin(async move {
            Ok(state
                .map(|line| Reminder {
                    key: None,
                    act: None,
                    next: None,
                    lines: vec![line],
                    verbatim: None,
                })
                .into_iter()
                .collect())
        })
    }

    fn call(
        &self,
        call: &ToolCall,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>> {
        let Some(tools) = &self.tools else {
            return Box::pin(async { Err("No tools in this test.".into()) });
        };
        let answered = tools.call(call, cancel);
        Box::pin(async move { Ok(answered.await) })
    }

    fn seen(
        &self,
        _run_id: &str,
        _files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(async { Ok(()) })
    }
}

impl TalkTools for Harness {
    fn listings(&self) -> Vec<nyaaai_contract::shapes::conversation::ToolListing> {
        self.held.listings()
    }

    fn call(&self, call: &ToolCall, cancel: &CancelToken) -> BoxFuture<'static, ToolAnswer> {
        let answered = self.held.call(call, cancel);
        let (calls, log) = (Arc::clone(&self.calls), Arc::clone(&self.log));
        let (name, input) = (call.tool.clone(), call.input.clone());
        Box::pin(async move {
            let answer = answered.await;
            let ok = !answer.result.is_error;
            locked(&calls).push(HarnessCall { name, ok });
            if !ok {
                log(&format!(
                    "  {} -> {}",
                    head_of(&stringify_json(&input), 160),
                    head_of(&answer.result.text, 200)
                ));
            }
            answer
        })
    }
}

impl ModelTestContext {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        row: ModelRow,
        view: ModelView,
        reasons: bool,
        hop: Vec<String>,
        pins: Option<Arc<dyn Pins>>,
        run: &ModelTestRun,
        d: ModelTestDeps,
        state: Arc<Mutex<TestState>>,
    ) -> Arc<Self> {
        let progress = run.progress.clone();
        let reported = Arc::clone(&state);
        let report: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Some(progress) = &progress {
                let held = locked(&reported).clone();
                progress(&held);
            }
        });
        // Tests run ungated.
        let lifecycle = RequestLifecycle::new(LifecycleDeps {
            gate: None,
            meter: d.meter.clone(),
            retry: None,
            scheduler: Arc::clone(&d.scheduler),
            budgets: None,
        });
        Arc::new(Self {
            runner: RunnerContext {
                state,
                report,
                cancel: run.cancel.clone(),
                runs: run.runs.unwrap_or(RUNS),
            },
            id,
            row,
            view,
            reasons,
            hop,
            d,
            pins,
            lifecycle,
        })
    }

    pub fn log(&self, line: &str) {
        if let Some(log) = &self.d.log {
            log(line);
        }
    }

    pub fn tag(&self) -> CallTag {
        CallTag {
            feature: "tester".to_owned(),
            lane: locked(&self.runner.state)
                .current
                .map(|check| check.as_str().to_owned()),
            folder: None,
        }
    }

    pub fn harness_tools(self: &Arc<Self>) -> Result<Harnessed, TestError> {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let me = Arc::clone(self);
        let tools: Arc<dyn TalkTools> = Arc::new(Harness {
            held: (self.d.tools.tools)()?,
            calls: Arc::clone(&calls),
            log: Arc::new(move |line: &str| me.log(line)),
        });
        Ok((tools, calls))
    }

    pub fn talk(self: &Arc<Self>, o: TalkOptions) -> Talk {
        let d = &self.d;
        let state = Arc::new(Mutex::new(None));
        let catalog = TesterCatalog {
            id: self.id.clone(),
            row: self.row.clone(),
            cache: o.cache.unwrap_or(self.row.cache),
            ctx: Arc::clone(self),
        };
        let engine = TesterEngine {
            // Tests run on zero-retention hosts.
            served: ServedByDeps {
                incarnation: Arc::clone(&d.incarnation),
                kind: Arc::clone(&d.kind),
                transport: Arc::clone(&d.transport),
                catalog: Arc::new(catalog),
                deps: d.deps.clone(),
                zdr_only: Arc::new(|| true),
            },
            pins: self.pins.clone(),
            lifecycle: self.lifecycle.clone(),
        };
        let listings = o
            .tools
            .as_ref()
            .map(|tools| tools.listings())
            .unwrap_or_default();
        let conversation = open(ConversationDeps {
            engine: Arc::new(engine),
            host: Arc::new(TalkHost {
                state: Arc::clone(&state),
                tools: o.tools,
            }),
            scheduler: Arc::clone(&d.scheduler),
            ids: Arc::clone(&d.ids),
            thread: empty_thread(
                d.ids.new_id(),
                (d.now)() as f64,
                Some(self.id.clone()),
                o.effort.map(|effort| effort.as_str().to_owned()),
            ),
            options: ConversationOptions {
                use_: o.use_.unwrap_or_else(|| CHAT.clone()),
                tag: self.tag(),
                sections: Some(tester_system()),
                rules: Vec::new(),
                pinned: None,
                reminders: Some(()),
                mode: None,
                tools: listings,
                step_cap: Some(o.step_cap.unwrap_or(MAX_STEPS)),
                uncached: None,
            },
            ready: None,
        });
        Talk {
            conversation,
            state,
            ctx: Arc::clone(self),
        }
    }

    /// Decides once whose outcome a turn's end is.
    fn ended(&self, result: &TurnResult, entries: &[KnownEntry]) -> Result<Ended, TestError> {
        use nyaaai_contract::shapes::thread::TurnOutcome;
        match result.outcome {
            TurnOutcome::Done => return Ok(Ended::Done),
            TurnOutcome::SchemaFailed => return Ok(Ended::Capped),
            TurnOutcome::Stopped => {
                if self.runner.cancel.is_cancelled() {
                    return Err(cancelled());
                }
                // Host stalls are distinct.
                if result.stopped != Some(StopReason::StepCap) {
                    return Err(TestError::Message(
                        "A turn ran past its deadline.".to_owned(),
                    ));
                }
                return Ok(Ended::Capped);
            }
            _ => {}
        }
        let last = entries.iter().rev().find_map(|entry| match entry {
            KnownEntry::Notice(held) => Some(held.notice.clone()),
            _ => None,
        });
        let Some(notice) = last else {
            return Err(TestError::Message(
                "A turn failed without a notice.".to_owned(),
            ));
        };
        if !models_notice(&notice) {
            return Err(TestError::Notice(Box::new(notice)));
        }
        Ok(Ended::Notice(notice))
    }

    pub fn failed(
        &self,
        name: &str,
        ran: &Turn,
        calls: &[HarnessCall],
    ) -> nyaaai_contract::shapes::model::CheckVerdict {
        let mut outcome = Object::new();
        match &ran.outcome {
            Ended::Done => outcome.insert("kind", Value::String("done".to_owned())),
            Ended::Capped => outcome.insert("kind", Value::String("capped".to_owned())),
            Ended::Notice(notice) => {
                outcome.insert("kind", Value::String("notice".to_owned()));
                outcome.insert("notice", notice.encode());
            }
        }
        let calls = calls
            .iter()
            .map(|call| {
                let mut held = Object::new();
                held.insert("name", Value::String(call.name.clone()));
                held.insert("ok", Value::Bool(call.ok));
                Value::Object(held)
            })
            .collect();
        let steps = ran
            .steps
            .iter()
            .map(|step| {
                let mut held = Object::new();
                held.insert(
                    "calls",
                    Value::Array(
                        step_calls(step)
                            .iter()
                            .map(|call| Value::String(call.tool.clone()))
                            .collect(),
                    ),
                );
                held.insert(
                    "text",
                    Value::Number(length_of(&text_of(Some(step))) as f64),
                );
                held.insert("reasoning", Value::Bool(reasoned(step)));
                Value::Object(held)
            })
            .collect();
        let said = text_of(ran.steps.last());
        let mut shown = Object::new();
        shown.insert("outcome", Value::Object(outcome));
        shown.insert("calls", Value::Array(calls));
        shown.insert("steps", Value::Array(steps));
        shown.insert("said", Value::String(head_of(&said, 160).to_owned()));
        self.log(&format!(
            "{name}: {}",
            stringify_json(&Value::Object(shown))
        ));
        nyaaai_contract::shapes::model::CheckVerdict::Fail
    }
}

impl Talk {
    pub async fn send(&self, prompt: String, asked: Asked) -> Result<Turn, TestError> {
        let ctx = &self.ctx;
        let cancel = &ctx.runner.cancel;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        *locked(&self.state) = asked.state;
        let held = self.conversation.clone();
        let stop: CancelListener = Arc::new(move || held.interrupt(StopReason::Person));
        cancel.on_cancel(&stop);
        let sent = self
            .conversation
            .send(
                MessageInput {
                    id: None,
                    text: prompt,
                    files: None,
                    reminders: None,
                    slots: None,
                },
                SendOptions {
                    deadline_ms: Some(asked.deadline_ms.or(ctx.d.turn_ms).unwrap_or(TURN_MS)),
                    answer: asked.answer,
                    run_id: None,
                    slots: None,
                },
            )
            .await;
        drop(stop);
        let result = match sent {
            Err(error) => return Err(TestError::Message(error.to_string())),
            Ok(Err(refusal)) => {
                return Err(TestError::Message(format!(
                    "The turn was refused: {}.",
                    refusal.as_str()
                )));
            }
            Ok(Ok(result)) => result,
        };
        let thread = self.conversation.current();
        let entries: Vec<KnownEntry> = thread
            .entries
            .iter()
            .filter(|entry| entry_run(entry) == Some(result.run_id.as_str()))
            .filter_map(|entry| match entry {
                Entry::KnownEntry(known) => Some(known.clone()),
                Entry::RawEntry(_) => None,
            })
            .collect();
        {
            let mut state = locked(&ctx.runner.state);
            for entry in entries.iter().filter(|entry| rules_of_known(entry).spend) {
                let Some(cost) = cost_of(entry) else {
                    continue;
                };
                state.spent += cost.usd;
                state.estimated |= cost.estimated;
            }
        }
        (ctx.runner.report)();
        Ok(Turn {
            outcome: ctx.ended(&result, &entries)?,
            steps: entries
                .into_iter()
                .filter_map(|entry| match entry {
                    KnownEntry::Step(step) => Some(step),
                    _ => None,
                })
                .collect(),
            answer: result.answer,
        })
    }
}
