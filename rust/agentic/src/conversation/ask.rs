//! One unrecorded model question.

use std::sync::Arc;

use nyaaai_contract::cancel::{CancelListener, CancelToken};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shapes::conversation::{
    AgentMode, AnswerSpec, ConversationOptions, LiveFrame, MessageInput, PromptSection, StopReason,
    ToolAnswer, ToolCall, ToolListing, TurnResult,
};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::reminder::{PinnedItem, Reminder};
use nyaaai_contract::shapes::step::{CanonicalRequestSchema, Effort, Turn, TurnUser};
use nyaaai_contract::shapes::thread::{KnownEntry, Slots, Spend, StepPart, Thread};
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::Scheduler;

use super::answer::answer_schema;
use super::budget::{PromptParts, RequestSizer};
use super::conversation::{
    ConversationDeps, ConversationEngine, ConversationError, ConversationHost, Ready, SendOptions,
    open_sized,
};
use super::front::system_of;
use crate::thread::entries::{empty_thread, is_known};
use crate::thread::prune::{added, spend_of};

////////////////////////////////
//  Interfaces & Types

#[derive(Clone)]
pub struct AskDeps {
    pub engine: Arc<dyn ConversationEngine>,
    pub scheduler: Arc<dyn Scheduler>,
    pub ids: Arc<dyn Ids + Send + Sync>,
    /// Sizes the question's requests; learns into it.
    pub sizer: Option<RequestSizer>,
}

/// Shown while a question works.
pub type Live = Arc<dyn Fn(&LiveFrame) + Send + Sync>;

/// Uses the run's stop token.
pub type Call = Arc<
    dyn Fn(&ToolCall, &CancelToken) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>>
        + Send
        + Sync,
>;

/// Per-request reminders.
pub type State =
    Arc<dyn Fn(&str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> + Send + Sync>;

/// Reports visible files.
pub type Seen = Arc<
    dyn Fn(&str, &[VisibleFile]) -> BoxFuture<'static, Result<(), ConversationError>> + Send + Sync,
>;

/// Optional question tools.
#[derive(Clone)]
pub struct QuestionTools {
    pub listings: Vec<ToolListing>,
    pub call: Call,
    /// None disables reminders.
    pub state: Option<State>,
    pub seen: Option<Seen>,
}

pub struct Question {
    pub model: String,
    pub effort: Option<Effort>,
    pub use_: ModelUse,
    pub tag: CallTag,
    /// Full prompt or suffix.
    pub system: Vec<PromptSection>,
    /// Engine sections first.
    pub engine: bool,
    /// Adds the mode notice.
    pub mode: Option<AgentMode>,
    /// Kept skills follow system.
    pub pinned: Option<Vec<PinnedItem>>,
    pub text: String,
    /// No tools means uncached.
    pub tools: Option<QuestionTools>,
    /// Run step limit.
    pub step_cap: Option<u64>,
    pub run_id: Option<String>,
    pub slots: Option<Slots>,
    pub answer: Option<AnswerSpec>,
    pub deadline_ms: Option<i64>,
    pub signal: Option<CancelToken>,
    /// Ready when the asker is at rest. Every request waits for it.
    pub ready: Option<Ready>,
    pub live: Option<Live>,
}

/// What a question's first request holds, as its run builds it.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestionParts {
    pub system: Vec<String>,
    pub history: Vec<Turn>,
    pub schema: Option<CanonicalRequestSchema>,
}

impl QuestionParts {
    pub fn parts(&self) -> PromptParts<'_> {
        PromptParts {
            system: &self.system,
            summary: None,
            history: &self.history,
            state: None,
            tools: None,
            schema: self.schema.as_ref().map(|held| &held.json),
        }
    }
}

/// How a question ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub result: TurnResult,
    /// Holds what every attempt cost.
    pub thread: Thread,
    /// Empty without a step.
    pub text: String,
    /// Billed requests, failures included.
    pub spent: Option<Spend>,
}

/// Stores nothing.
struct NoHost {
    tools: Option<QuestionTools>,
    live: Option<Live>,
}

impl ConversationHost for NoHost {
    fn store(
        &self,
        _event: &ThreadEvent,
        _thread: &Thread,
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(async { Ok(()) })
    }

    fn state(&self, run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> {
        match self.tools.as_ref().and_then(|tools| tools.state.as_ref()) {
            Some(state) => state(run_id),
            None => Box::pin(async { Ok(Vec::new()) }),
        }
    }

    fn call(
        &self,
        call: &ToolCall,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>> {
        match &self.tools {
            Some(tools) => (tools.call)(call, cancel),
            None => Box::pin(async { Err("A question has no tools.".into()) }),
        }
    }

    fn seen(
        &self,
        run_id: &str,
        files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        match self.tools.as_ref().and_then(|tools| tools.seen.as_ref()) {
            Some(seen) => seen(run_id, files),
            None => Box::pin(async { Ok(()) }),
        }
    }

    fn live(&self, frame: &LiveFrame) {
        if let Some(live) = &self.live {
            live(frame);
        }
    }
}

////////////////////////////////
//  Functions & Helpers

/// Tool-free requests skip cache.
fn options_of(question: &Question) -> ConversationOptions {
    let listings = question.tools.as_ref().map(|tools| tools.listings.clone());
    ConversationOptions {
        use_: question.use_.clone(),
        tag: question.tag.clone(),
        sections: (!question.engine).then(Vec::new),
        rules: question.system.clone(),
        pinned: question.pinned.clone(),
        reminders: None,
        mode: question.mode.clone(),
        uncached: listings.is_none().then_some(()),
        tools: listings.unwrap_or_default(),
        step_cap: question.step_cap,
    }
}

/// Final answer text.
fn last_text(thread: &Thread) -> String {
    let step = thread
        .entries
        .iter()
        .rev()
        .find_map(|entry| match is_known(entry) {
            Some(KnownEntry::Step(step)) => Some(step),
            _ => None,
        });
    let Some(step) = step else {
        return String::new();
    };
    let texts: Vec<_> = step
        .parts
        .iter()
        .filter_map(|part| match part {
            StepPart::Text(text) => Some(text),
            _ => None,
        })
        .collect();
    let last: Vec<&str> = texts
        .iter()
        .filter(|text| text.phase.as_deref() == Some("final_answer"))
        .map(|text| text.text.as_str())
        .collect();
    if last.is_empty() {
        texts.iter().map(|text| text.text.as_str()).collect()
    } else {
        last.concat()
    }
}

/// What a question's first request holds, as its run builds it.
pub fn question_parts(question: &Question) -> QuestionParts {
    let options = options_of(question);
    QuestionParts {
        system: system_of(&options),
        history: vec![Turn::User(TurnUser {
            text: question.text.clone(),
        })],
        schema: answer_schema(question.answer.as_ref()),
    }
}

/// Host failures return errors.
pub async fn ask(deps: AskDeps, question: Question) -> Result<Asked, ConversationError> {
    let options = options_of(&question);
    let thread = empty_thread(
        deps.ids.new_id(),
        deps.scheduler.now_ms() as f64,
        Some(question.model),
        question.effort.map(|effort| effort.as_str().to_owned()),
    );
    let sizer = deps.sizer.unwrap_or_default();
    let talk = open_sized(
        ConversationDeps {
            engine: deps.engine,
            host: Arc::new(NoHost {
                tools: question.tools,
                live: question.live,
            }),
            scheduler: deps.scheduler,
            ids: deps.ids,
            thread,
            options,
            ready: question.ready,
        },
        sizer,
    );
    let asked = talk.clone();
    let stop: CancelListener = Arc::new(move || asked.interrupt(StopReason::Person));
    if let Some(signal) = &question.signal {
        signal.on_cancel(&stop);
    }
    let sending = talk.send(
        MessageInput {
            id: None,
            text: question.text,
            files: None,
            reminders: None,
            slots: None,
        },
        SendOptions {
            deadline_ms: question.deadline_ms,
            answer: question.answer,
            run_id: question.run_id,
            slots: question.slots,
        },
    );
    if question.signal.is_some_and(|signal| signal.is_cancelled()) {
        stop();
    }
    let result = match sending.await? {
        Ok(result) => result,
        Err(refusal) => {
            return Err(format!("The question was refused: {}.", refusal.as_str()).into());
        }
    };
    let thread = talk.current();
    let spent = thread
        .entries
        .iter()
        .fold(thread.pruned.clone(), |total, entry| {
            added(total.as_ref(), spend_of(entry).as_ref())
        });
    Ok(Asked {
        result,
        text: last_text(&thread),
        spent,
        thread,
    })
}
