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
use nyaaai_contract::shapes::step::Effort;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::Scheduler;

use super::budget::TokenEstimator;
use super::conversation::{
    ConversationDeps, ConversationEngine, ConversationError, ConversationHost, Ready, SendOptions,
    open_sized,
};
use crate::thread::entries::empty_thread;

////////////////////////////////
//  Interfaces & Types

#[derive(Clone)]
pub struct AskDeps {
    pub engine: Arc<dyn ConversationEngine>,
    pub scheduler: Arc<dyn Scheduler>,
    pub ids: Arc<dyn Ids + Send + Sync>,
    /// Sizes the question's requests; learns into it.
    pub estimator: Option<TokenEstimator>,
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

/// How it ended, and the record, which holds what every attempt cost.
pub async fn ask(deps: AskDeps, question: Question) -> Result<Asked, ConversationError> {
    let thread = empty_thread(
        deps.ids.new_id(),
        deps.scheduler.now_ms() as f64,
        Some(question.model),
        question.effort.map(|effort| effort.as_str().to_owned()),
    );
    let estimator = deps.estimator.unwrap_or_default();
    let talk = open_sized(
        ConversationDeps {
            engine: deps.engine,
            host: Arc::new(NoHost {
                live: question.live,
            }),
            scheduler: deps.scheduler,
            ids: deps.ids,
            thread,
            options: ConversationOptions {
                use_: question.use_,
                tag: question.tag,
                sections: Some(Vec::new()),
                rules: question.system,
                pinned: None,
                reminders: None,
                tools: Vec::new(),
                step_cap: None,
                uncached: Some(()),
            },
            ready: question.ready,
        },
        estimator,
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
