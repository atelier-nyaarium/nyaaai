//! One question to a model, with no record kept and no tools.

use std::sync::Arc;

use nyaaai_contract::cancel::{CancelListener, CancelToken};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shapes::conversation::{
    AnswerSpec, ConversationOptions, LiveFrame, MessageInput, PromptSection, StopReason,
    ToolAnswer, ToolCall, TurnResult,
};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::step::{CanonicalRequestSchema, Effort, Turn, TurnUser};
use nyaaai_contract::shapes::thread::Thread;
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
use crate::thread::entries::empty_thread;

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

pub struct Question {
    pub model: String,
    pub effort: Option<Effort>,
    pub use_: ModelUse,
    pub tag: CallTag,
    /// The whole system prompt.
    pub system: Vec<PromptSection>,
    pub text: String,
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
}

/// Stores nothing.
struct NoHost {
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

    fn state(&self, _run_id: &str) -> BoxFuture<'static, Result<Vec<Reminder>, ConversationError>> {
        Box::pin(async { Ok(Vec::new()) })
    }

    fn call(
        &self,
        _call: &ToolCall,
        _cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<ToolAnswer, ConversationError>> {
        Box::pin(async { Err("A question has no tools.".into()) })
    }

    fn seen(
        &self,
        _run_id: &str,
        _files: &[VisibleFile],
    ) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(async { Ok(()) })
    }

    fn live(&self, frame: &LiveFrame) {
        if let Some(live) = &self.live {
            live(frame);
        }
    }
}

////////////////////////////////
//  Functions & Helpers

fn options_of(use_: ModelUse, tag: CallTag, system: Vec<PromptSection>) -> ConversationOptions {
    ConversationOptions {
        use_,
        tag,
        sections: Some(Vec::new()),
        rules: system,
        pinned: None,
        reminders: None,
        tools: Vec::new(),
        step_cap: None,
        uncached: Some(()),
    }
}

/// What a question's first request holds, as its run builds it.
pub fn question_parts(question: &Question) -> QuestionParts {
    let options = options_of(
        question.use_.clone(),
        question.tag.clone(),
        question.system.clone(),
    );
    QuestionParts {
        system: system_of(&options),
        history: vec![Turn::User(TurnUser {
            text: question.text.clone(),
        })],
        schema: answer_schema(question.answer.as_ref()),
    }
}

/// How it ended, and the record, which holds what every attempt cost.
pub async fn ask(deps: AskDeps, question: Question) -> Result<Asked, ConversationError> {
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
                live: question.live,
            }),
            scheduler: deps.scheduler,
            ids: deps.ids,
            thread,
            options: options_of(question.use_, question.tag, question.system),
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
            run_id: None,
            slots: None,
        },
    );
    if question.signal.is_some_and(|signal| signal.is_cancelled()) {
        stop();
    }
    match sending.await? {
        Ok(result) => Ok(Asked {
            result,
            thread: talk.current(),
        }),
        Err(refusal) => Err(format!("The question was refused: {}.", refusal.as_str()).into()),
    }
}
