//! How a run waits for a request or a stop, and how it ends.

use std::future::ready;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;
use nyaaai_contract::shapes::health::Notice;
use nyaaai_contract::shapes::model::Unresolved;
use nyaaai_contract::shapes::provider::NoticeKind;
use nyaaai_contract::shapes::thread::TurnOutcome;
use nyaaai_contract::shapes::thread_event::{ThreadEvent, ThreadEventNotice};

use super::conversation::{ConversationError, RunPort};
use crate::lifecycle::lifecycle::{Ended, empty_notice};

////////////////////////////////
//  Interfaces & Types

/// What a run's end leaves its host.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    pub answer: Option<Value>,
    pub question: Option<String>,
    pub issues: Option<Vec<String>>,
    /// The refused answer's text.
    pub last: Option<String>,
}

/// How a run ended; the caller records it.
#[derive(Debug, Clone, PartialEq)]
pub struct RunEnded {
    pub outcome: TurnOutcome,
    /// The last step's finish.
    pub finish: Option<String>,
    pub held: Held,
}

/// How a request ended: its answer, or `None` when the stop came first. Judges nothing.
pub type Outcome<'a, T> = BoxFuture<'a, Option<T>>;

////////////////////////////////
//  Constants

pub const NOTHING: Held = Held {
    answer: None,
    question: None,
    issues: None,
    last: None,
};

pub const STOPPED: RunEnded = RunEnded {
    outcome: TurnOutcome::Stopped,
    finish: None,
    held: NOTHING,
};

pub const FAILED: RunEnded = RunEnded {
    outcome: TurnOutcome::Failed,
    finish: None,
    held: NOTHING,
};

////////////////////////////////
//  Functions & Helpers

pub fn refused(routes: &Unresolved) -> Notice {
    Notice {
        entry: routes.entry.clone(),
        ..empty_notice(NoticeKind::parse(routes.refusal.as_str()).unwrap_or(NoticeKind::NoModel))
    }
}

/// Asks now, unless stopped; then waits for the answer, or the stop.
pub fn ended<'a, T: Send + 'a>(
    signal: &CancelToken,
    request: impl FnOnce() -> BoxFuture<'a, T>,
) -> Outcome<'a, T> {
    if signal.is_cancelled() {
        return Box::pin(ready(None));
    }
    let answer = request();
    let signal = signal.clone();
    Box::pin(async move { signal.run_until(answer).await })
}

/// Asks at rest and takes the answer at rest. `None` once stopped: whatever came is dropped.
pub async fn asked<'a, T: Send + 'a>(
    p: &RunPort,
    request: impl FnOnce() -> BoxFuture<'a, T>,
) -> Result<Option<T>, ConversationError> {
    let signal = p.signal();
    let waiting = p.quiet(|| ended(signal, request)).await?;
    let outcome = p.alongside(waiting).await;
    p.quiet(|| outcome.filter(|_| !signal.is_cancelled())).await
}

pub async fn ended_as(p: &RunPort, ended: Ended) -> Result<RunEnded, ConversationError> {
    let Ended::Notice(notice) = ended else {
        return Ok(STOPPED);
    };
    let stopped = p
        .quiet(|| {
            let stopped = p.signal().is_cancelled();
            if !stopped {
                // Sealed before the notice lands.
                p.seal();
            }
            stopped
        })
        .await?;
    if stopped {
        return Ok(STOPPED);
    }
    p.land(ThreadEvent::Notice(ThreadEventNotice {
        id: p.new_id(),
        run_id: p.run_id().to_owned(),
        at: p.now(),
        notice,
    }))
    .await?;
    Ok(FAILED)
}
