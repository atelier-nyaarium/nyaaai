//! One entry's key status; a newer read drops the last.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::fetch::{Budget, Span, span};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::provider::{KeyState, KeyStateChecking, KeyStateUnreachable};
use nyaaai_contract::time::Scheduler;
use tokio::runtime::Handle;
use tokio::sync::{oneshot, watch};

/// A check that ended without a state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Failed;

/// One check under its span; `Ok(None)` ended without effect.
pub type Check =
    Arc<dyn Fn(Arc<Span>) -> BoxFuture<'static, Result<Option<KeyState>, Failed>> + Send + Sync>;

/// Told each state the reader shows.
pub type Shown = Arc<dyn Fn(KeyState) + Send + Sync>;

struct Inner {
    scheduler: Arc<dyn Scheduler>,
    /// Each check's span opens from it.
    budget: Budget,
    runtime: Handle,
    check: Check,
    shown: Shown,
    last: Mutex<Option<Arc<Read>>>,
    running: watch::Sender<usize>,
}

/// One read, and its span once made.
struct Read {
    abort: CancelToken,
    limit: Mutex<Option<Arc<Span>>>,
}

impl Read {
    /// Drops the check, its timer at once.
    fn end(&self) {
        self.abort.cancel();
        let limit = locked(&self.limit).take();
        if let Some(limit) = limit {
            limit.clear();
        }
    }

    /// Cancelled before the span was made: it is cleared here.
    fn hold(&self, limit: &Arc<Span>) {
        let ended = {
            let mut held = locked(&self.limit);
            let ended = self.abort.is_cancelled();
            if !ended {
                *held = Some(Arc::clone(limit));
            }
            ended
        };
        if ended {
            limit.clear();
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A future whose panic ends it with none.
struct Caught<F>(Pin<Box<F>>);

impl<F: Future> Future for Caught<F> {
    type Output = Option<F::Output>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        match catch_unwind(AssertUnwindSafe(|| self.0.as_mut().poll(context))) {
            Ok(Poll::Ready(held)) => Poll::Ready(Some(held)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(None),
        }
    }
}

/// Ends a check's count when its task ends, by a panic too.
struct Count(Arc<Inner>);

impl Drop for Count {
    fn drop(&mut self) {
        self.0.running.send_modify(|count| *count -= 1);
    }
}

/// One entry's key status.
#[derive(Clone)]
pub struct KeyReader {
    inner: Arc<Inner>,
}

impl KeyReader {
    /// Each check's span comes from `scheduler` and `budget`; a check runs on `runtime`.
    pub fn new(
        scheduler: Arc<dyn Scheduler>,
        runtime: Handle,
        budget: Budget,
        check: Check,
        shown: Shown,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                scheduler,
                budget,
                runtime,
                check,
                shown,
                last: Mutex::new(None),
                running: watch::channel(0).0,
            }),
        }
    }

    /// Shows `checking`, then the state unless a newer read or dispose won; failure or deadline shows `unreachable`.
    pub fn read(&self) -> BoxFuture<'static, ()> {
        let abort = CancelToken::new();
        let own = Arc::new(Read {
            abort: abort.clone(),
            limit: Mutex::new(None),
        });
        let previous = locked(&self.inner.last).replace(Arc::clone(&own));
        if let Some(previous) = previous {
            previous.end();
        }
        (self.inner.shown)(KeyState::Checking(KeyStateChecking {}));
        let limit = Arc::new(span(
            &self.inner.scheduler,
            &self.inner.budget,
            Some(&abort),
        ));
        own.hold(&limit);
        // A check that throws at once is a failed check and leaves no timer.
        let Ok(work) = catch_unwind(AssertUnwindSafe(|| (self.inner.check)(Arc::clone(&limit))))
        else {
            if !abort.is_cancelled() {
                (self.inner.shown)(KeyState::Unreachable(KeyStateUnreachable {}));
            }
            limit.clear();
            return Box::pin(async {});
        };
        self.inner.running.send_modify(|count| *count += 1);
        let count = Count(Arc::clone(&self.inner));
        let (done, ended) = oneshot::channel::<()>();
        let inner = Arc::clone(&self.inner);
        let finish = async move {
            let _count = count;
            // Raced against the span: a miss shows `unreachable`, a later answer is dropped.
            let raced = limit.token().run_until(Caught(Box::pin(work))).await;
            if !abort.is_cancelled() {
                match raced.flatten() {
                    Some(Ok(Some(state))) => (inner.shown)(state),
                    Some(Ok(None)) => {}
                    Some(Err(Failed)) | None => {
                        (inner.shown)(KeyState::Unreachable(KeyStateUnreachable {}));
                    }
                }
            }
            limit.clear();
            drop(_count);
            let _ = done.send(());
        };
        self.inner.runtime.spawn(finish);
        Box::pin(async move {
            let _ = ended.await;
        })
    }

    /// Running, counting a dropped check until it ends.
    pub fn busy(&self) -> bool {
        *self.inner.running.borrow() > 0
    }

    /// Answers when no check is running, having waited for those that were.
    pub fn idle(&self) -> BoxFuture<'static, ()> {
        let mut running = self.inner.running.subscribe();
        Box::pin(async move {
            let _ = running.wait_for(|count| *count == 0).await;
        })
    }

    /// Drops the running check, its timer at once.
    pub fn dispose(&self) {
        let last = locked(&self.inner.last).clone();
        if let Some(last) = last {
            last.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use nyaaai_contract::fetch::{BudgetName, budgets};
    use nyaaai_contract::shapes::provider::KeyStateNone;
    use nyaaai_contract::time::SystemScheduler;

    use super::*;

    #[test]
    fn a_read_from_a_plain_thread_sets_its_deadline_and_reaches_its_state() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        let shown: Arc<Mutex<Vec<KeyState>>> = Arc::default();
        let reader = KeyReader::new(
            Arc::new(SystemScheduler::new(runtime.handle().clone())),
            runtime.handle().clone(),
            budgets().get(BudgetName::KeyCheck).clone(),
            Arc::new(|_| Box::pin(async { Ok(Some(KeyState::None(KeyStateNone {}))) })),
            {
                let shown = Arc::clone(&shown);
                Arc::new(move |state| locked(&shown).push(state))
            },
        );
        let read = std::thread::scope(|scope| scope.spawn(|| reader.read()).join().unwrap());
        runtime.block_on(read);
        assert_eq!(
            *locked(&shown),
            vec![
                KeyState::Checking(KeyStateChecking {}),
                KeyState::None(KeyStateNone {})
            ]
        );
        assert!(!reader.busy());
    }
}
