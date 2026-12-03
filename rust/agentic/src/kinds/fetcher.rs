//! One shared, cached refresh with a wait after a failure, run on the runtime it is given.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use tokio::runtime::Handle;
use tokio::sync::watch;

/// The twelve hours a good listing holds.
pub const TTL_MS: i64 = 12 * 60 * 60 * 1000;
/// The wait after a failed refresh.
pub const RETRY_MS: i64 = 60_000;

/// Tells the owner a refresh stored its data; what it does changes nothing.
pub type Told = Box<dyn FnOnce() + Send>;

/// How a refresh ended.
pub enum Refreshed<T> {
    /// The data is stored first, then `told` runs outside any lock.
    Good {
        value: T,
        at: i64,
        told: Option<Told>,
    },
    Failed {
        at: i64,
    },
}

/// The caller's cancel ended its own wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aborted;

type Answer<T> = watch::Receiver<Option<Option<T>>>;

struct State<T> {
    good: Option<(T, i64)>,
    failed_at: Option<i64>,
    inflight: Option<Answer<T>>,
    /// Key changes so far.
    keyed: u64,
}

impl<T: Clone> State<T> {
    /// What a refresh ended with counts only for the key it began with.
    fn store(&mut self, began: u64, outcome: Refreshed<T>) -> Option<Told> {
        if began != self.keyed {
            return None;
        }
        match outcome {
            Refreshed::Good { value, at, told } => {
                self.good = Some((value, at));
                self.failed_at = None;
                told
            }
            Refreshed::Failed { at } => {
                self.failed_at = Some(at);
                None
            }
        }
    }
}

/// What a call waits for.
pub enum Waiter<T> {
    Ready(Option<T>),
    Pending(Answer<T>),
}

impl<T: Clone> Waiter<T> {
    pub async fn wait(self) -> Option<T> {
        match self {
            Self::Ready(held) => held,
            Self::Pending(mut answer) => match answer.wait_for(Option::is_some).await {
                Ok(held) => held.clone().flatten(),
                Err(_) => None,
            },
        }
    }

    /// The answer, or `Aborted` when the caller's token cancels.
    pub async fn raced(self, cancel: Option<&CancelToken>) -> Result<Option<T>, Aborted> {
        match cancel {
            None => Ok(self.wait().await),
            Some(token) if token.is_cancelled() => Err(Aborted),
            Some(token) => token.run_until(self.wait()).await.ok_or(Aborted),
        }
    }
}

/// The last good data and the one refresh in flight.
pub struct Fetcher<T> {
    state: Arc<Mutex<State<T>>>,
    runtime: Handle,
}

fn locked<T>(state: &Mutex<State<T>>) -> MutexGuard<'_, State<T>> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Ends a refresh's mark when the task ends, by a panic too.
struct Finish<T> {
    state: Arc<Mutex<State<T>>>,
    send: Option<watch::Sender<Option<Option<T>>>>,
}

impl<T: Clone> Finish<T> {
    /// Ends with the last good data; a key change since `began` answers the one to begin with.
    fn end(&mut self, began: u64) -> Result<(), u64> {
        let (send, result) = {
            let mut state = locked(&self.state);
            if began != state.keyed {
                return Err(state.keyed);
            }
            state.inflight = None;
            let result = state.good.as_ref().map(|(value, _)| value.clone());
            (self.send.take(), result)
        };
        if let Some(send) = send {
            let _ = send.send(Some(result));
        }
        Ok(())
    }
}

impl<T> Drop for Finish<T> {
    fn drop(&mut self) {
        if let Some(send) = self.send.take() {
            locked(&self.state).inflight = None;
            let _ = send.send(Some(None));
        }
    }
}

impl<T: Clone + Send + Sync + 'static> Fetcher<T> {
    /// A refresh runs on `runtime`, whatever thread asks.
    pub fn new(runtime: Handle) -> Self {
        Self {
            runtime,
            state: Arc::new(Mutex::new(State {
                good: None,
                failed_at: None,
                inflight: None,
                keyed: 0,
            })),
        }
    }

    /// The last good data, whatever its age.
    pub fn good(&self) -> Option<T> {
        locked(&self.state)
            .good
            .as_ref()
            .map(|(value, _)| value.clone())
    }

    /// A failure is forgotten, so the next call may refresh.
    pub fn retry(&self) {
        locked(&self.state).failed_at = None;
    }

    /// The key changed: the refresh in flight is dropped and made again once it ends.
    pub fn rekeyed(&self) {
        locked(&self.state).keyed += 1;
    }

    /// Whether a refresh is running.
    pub fn running(&self) -> bool {
        locked(&self.state).inflight.is_some()
    }

    /// Answers when no refresh is running, having waited for the one that was.
    pub fn idle(&self) -> impl Future<Output = ()> + Send + use<T> {
        let state = Arc::clone(&self.state);
        async move {
            loop {
                let running = locked(&state).inflight.clone();
                let Some(mut answer) = running else {
                    return;
                };
                let _ = answer.wait_for(Option::is_some).await;
            }
        }
    }

    /// Serves fresh or recently failed data; else one shared refresh. `start` runs at the call,
    /// and again after a key change.
    pub fn fetched(
        &self,
        now: i64,
        ttl: i64,
        start: impl Fn() -> BoxFuture<'static, Refreshed<T>> + Send + 'static,
    ) -> Waiter<T> {
        let state = locked(&self.state);
        if let Some((value, at)) = &state.good
            && now - at < ttl
        {
            return Waiter::Ready(Some(value.clone()));
        }
        if state
            .failed_at
            .is_some_and(|failed| now - failed < RETRY_MS)
        {
            return Waiter::Ready(state.good.as_ref().map(|(value, _)| value.clone()));
        }
        self.join_or_start(state, start)
    }

    /// Refreshes whatever the age of the data, or joins the refresh in flight.
    pub fn refresh_now(
        &self,
        start: impl Fn() -> BoxFuture<'static, Refreshed<T>> + Send + 'static,
    ) -> Waiter<T> {
        let state = locked(&self.state);
        self.join_or_start(state, start)
    }

    fn join_or_start(
        &self,
        mut state: MutexGuard<'_, State<T>>,
        start: impl Fn() -> BoxFuture<'static, Refreshed<T>> + Send + 'static,
    ) -> Waiter<T> {
        if let Some(answer) = &state.inflight {
            return Waiter::Pending(answer.clone());
        }
        let (send, answer) = watch::channel(None);
        state.inflight = Some(answer.clone());
        let mut began = state.keyed;
        drop(state);
        // Its drop ends the mark, also when `start` panics.
        let mut finish = Finish {
            state: Arc::clone(&self.state),
            send: Some(send),
        };
        let mut refresh = start();
        let shared = Arc::clone(&self.state);
        self.runtime.spawn(async move {
            loop {
                let outcome = refresh.await;
                let told = locked(&shared).store(began, outcome);
                if let Some(told) = told {
                    let _ = catch_unwind(AssertUnwindSafe(told));
                }
                let Err(keyed) = finish.end(began) else {
                    return;
                };
                began = keyed;
                refresh = start();
            }
        });
        Waiter::Pending(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
    }

    fn good(value: i32) -> BoxFuture<'static, Refreshed<i32>> {
        Box::pin(async move {
            Refreshed::Good {
                value,
                at: 0,
                told: None,
            }
        })
    }

    #[test]
    fn a_refresh_asked_from_a_plain_thread_runs_on_the_given_runtime() {
        let runtime = runtime();
        let fetcher = Fetcher::new(runtime.handle().clone());
        let waiter = std::thread::scope(|scope| {
            scope
                .spawn(|| fetcher.fetched(0, 10, || good(2)))
                .join()
                .expect("joined")
        });
        assert_eq!(runtime.block_on(waiter.wait()), Some(2));
    }

    #[test]
    fn a_refresh_that_panics_tells_no_data_and_the_next_call_tries_again() {
        runtime().block_on(async {
            let fetcher = Fetcher::new(Handle::current());
            let waiter = fetcher.fetched(0, 10, || Box::pin(async { panic!("a decoder bug") }));
            assert_eq!(waiter.wait().await, None);
            fetcher.idle().await;
            let answer = fetcher.fetched(0, 10, || good(3)).wait().await;
            assert_eq!(answer, Some(3));
        });
    }

    #[test]
    fn a_start_that_panics_leaves_no_mark() {
        runtime().block_on(async {
            let fetcher = Arc::new(Fetcher::new(Handle::current()));
            let reader = Arc::clone(&fetcher);
            let failed = catch_unwind(AssertUnwindSafe(|| {
                // It may read the fetcher.
                fetcher.fetched(0, 10, move || panic!("no deadline {}", reader.running()))
            }));
            assert!(failed.is_err());
            let answer = fetcher.fetched(0, 10, || good(4)).wait().await;
            assert_eq!(answer, Some(4));
        });
    }

    #[test]
    fn a_told_that_panics_changes_nothing() {
        runtime().block_on(async {
            let fetcher = Fetcher::new(Handle::current());
            let waiter = fetcher.fetched(0, 10, || {
                Box::pin(async {
                    Refreshed::Good {
                        value: 5,
                        at: 0,
                        told: Some(Box::new(|| panic!("a listener"))),
                    }
                })
            });
            assert_eq!(waiter.wait().await, Some(5));
            assert_eq!(fetcher.good(), Some(5));
            fetcher.idle().await;
            assert_eq!(fetcher.fetched(1, 10, || good(6)).wait().await, Some(5));
        });
    }

    #[test]
    fn the_data_is_stored_before_told_runs() {
        runtime().block_on(async {
            let fetcher = Arc::new(Fetcher::new(Handle::current()));
            let seen = Arc::new(Mutex::new(None));
            let reader = Arc::clone(&fetcher);
            let told_seen = Arc::clone(&seen);
            let waiter = fetcher.fetched(0, 10, move || {
                let (reader, told_seen) = (Arc::clone(&reader), Arc::clone(&told_seen));
                Box::pin(async move {
                    Refreshed::Good {
                        value: 7,
                        at: 0,
                        told: Some(Box::new(move || {
                            *told_seen.lock().expect("held") = reader.good();
                        })),
                    }
                })
            });
            waiter.wait().await;
            assert_eq!(*seen.lock().expect("held"), Some(7));
        });
    }
}
