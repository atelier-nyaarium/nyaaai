//! One question to a model, with no record kept and no tools.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shapes::conversation::{
    AnswerSpec, ConversationOptions, MessageInput, PromptSection, StopReason, ToolAnswer, ToolCall,
    TurnResult,
};
use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::model::ModelUse;
use nyaaai_contract::shapes::step::Effort;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_contract::shapes::thread_event::ThreadEvent;
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::Scheduler;

use super::conversation::{
    ConversationDeps, ConversationEngine, ConversationError, ConversationHost, SendOptions, open,
};
use crate::thread::entries::empty_thread;

////////////////////////////////
//  Interfaces & Types

pub struct AskDeps {
    pub engine: Arc<dyn ConversationEngine>,
    pub scheduler: Arc<dyn Scheduler>,
    pub ids: Arc<dyn Ids + Send + Sync>,
}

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
}

/// How a question ended.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub result: TurnResult,
    /// Holds what every attempt cost.
    pub thread: Thread,
}

/// Stores nothing.
struct NoHost;

impl ConversationHost for NoHost {
    fn store(&self, _event: &ThreadEvent) -> BoxFuture<'static, Result<(), ConversationError>> {
        Box::pin(async { Ok(()) })
    }

    fn state(
        &self,
        _run_id: &str,
    ) -> BoxFuture<'static, Result<Option<String>, ConversationError>> {
        Box::pin(async { Ok(None) })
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
}

////////////////////////////////
//  Functions & Helpers

/// Ends with the work; `stop` runs once, at the cancel.
async fn stopping<T>(
    signal: Option<&CancelToken>,
    stop: impl Fn(),
    work: impl Future<Output = T>,
) -> T {
    let mut work = pin!(work);
    let Some(signal) = signal else {
        return work.await;
    };
    let mut cancelled = pin!(signal.cancelled());
    let mut stopped = false;
    poll_fn(|cx| {
        if !stopped && cancelled.as_mut().poll(cx).is_ready() {
            stopped = true;
            stop();
        }
        work.as_mut().poll(cx)
    })
    .await
}

/// How it ended, and the record, which holds what every attempt cost.
pub async fn ask(deps: AskDeps, question: Question) -> Result<Asked, ConversationError> {
    let thread = empty_thread(
        deps.ids.new_id(),
        deps.scheduler.now_ms() as f64,
        Some(question.model),
        question.effort.map(|effort| effort.as_str().to_owned()),
    );
    let talk = open(ConversationDeps {
        engine: deps.engine,
        host: Arc::new(NoHost),
        scheduler: deps.scheduler,
        ids: deps.ids,
        thread,
        options: ConversationOptions {
            use_: question.use_,
            tag: question.tag,
            sections: Some(Vec::new()),
            rules: question.system,
            tools: Vec::new(),
            step_cap: None,
        },
    });
    let sending = talk.send(
        MessageInput {
            text: question.text,
            files: None,
            note: None,
            slots: None,
        },
        SendOptions {
            deadline_ms: question.deadline_ms,
            answer: question.answer,
        },
    );
    let stop = || talk.interrupt(StopReason::Person);
    match stopping(question.signal.as_ref(), stop, sending).await? {
        Ok(result) => Ok(Asked {
            result,
            thread: talk.current(),
        }),
        Err(refusal) => Err(format!("The question was refused: {}.", refusal.as_str()).into()),
    }
}
