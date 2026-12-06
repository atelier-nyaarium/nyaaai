//! Blocking work, awaited.

use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

////////////////////////////////
//  Interfaces & Types

type State<T> = (Option<T>, Vec<Waker>);

/// One value another thread sets.
pub struct Answer<T> {
    state: Mutex<State<T>>,
    set: Condvar,
}

/// Awaits a clone of the value.
pub struct Answered<T>(pub Arc<Answer<T>>);

/// Awaits the value itself; one awaiter.
struct Taken<T>(Arc<Answer<T>>);

////////////////////////////////
//  Functions & Helpers

/// A panic elsewhere leaves the value usable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn wait_on<T>(waker: &Waker, state: &mut State<T>) {
    if !state.1.iter().any(|held| held.will_wake(waker)) {
        state.1.push(waker.clone());
    }
}

////////////////////////////////
//  Classes

impl<T> Answer<T> {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((None, Vec::new())),
            set: Condvar::new(),
        })
    }

    /// The first value stands.
    pub fn set(&self, value: T) {
        let wakers = {
            let mut state = lock(&self.state);
            if state.0.is_some() {
                return;
            }
            state.0 = Some(value);
            std::mem::take(&mut state.1)
        };
        self.set.notify_all();
        for waker in wakers {
            waker.wake();
        }
    }
}

impl<T: Clone> Answer<T> {
    pub fn get(&self) -> Option<T> {
        lock(&self.state).0.clone()
    }

    /// Blocks.
    pub fn wait(&self) -> T {
        let mut state = lock(&self.state);
        loop {
            if let Some(value) = &state.0 {
                return value.clone();
            }
            state = self
                .set
                .wait(state)
                .unwrap_or_else(|poison| poison.into_inner());
        }
    }

    /// Blocks up to `limit`.
    pub fn wait_for(&self, limit: Duration) -> Option<T> {
        let state = lock(&self.state);
        let (state, _) = self
            .set
            .wait_timeout_while(state, limit, |state| state.0.is_none())
            .unwrap_or_else(|poison| poison.into_inner());
        state.0.clone()
    }
}

impl<T: Clone> Future for Answered<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = lock(&self.0.state);
        if let Some(value) = &state.0 {
            return Poll::Ready(value.clone());
        }
        wait_on(context.waker(), &mut state);
        Poll::Pending
    }
}

impl<T> Future for Taken<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = lock(&self.0.state);
        if let Some(value) = state.0.take() {
            return Poll::Ready(value);
        }
        wait_on(context.waker(), &mut state);
        Poll::Pending
    }
}

////////////////////////////////
//  Functions

/// A named thread of this library.
pub fn start(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name("nyaaai-work".to_owned())
        .spawn(work)
        .map(drop)
}

/// Runs blocking work on its own thread, awaited.
pub async fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let answer = Answer::new();
    let held = Arc::clone(&answer);
    start(move || held.set(work()))?;
    Ok(Taken(answer).await)
}
