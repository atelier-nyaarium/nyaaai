//! Serializes same-file writers process-wide.

use std::collections::{HashMap, VecDeque};
use std::future::{Future, poll_fn};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};

use crate::paths::{lexical_path, resolved_path};

////////////////////////////////
//  Interfaces & Types

/// Per-file FIFO queues.
#[derive(Default)]
struct Table {
    made: u64,
    queues: HashMap<PathBuf, VecDeque<u64>>,
    wakers: HashMap<u64, Waker>,
}

/// Drop removes this turn from queues.
struct Turn {
    id: u64,
    files: Vec<PathBuf>,
}

/// Work must not reacquire held files.
#[derive(Debug, Clone, Copy, Default)]
pub struct PathLocks;

////////////////////////////////
//  Constants

/// Process-wide lock table.
static HELD: LazyLock<Mutex<Table>> = LazyLock::new(Mutex::default);

////////////////////////////////
//  Functions & Helpers

fn table() -> MutexGuard<'static, Table> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Resolves existing paths; exclusive create settles missing-name aliases.
fn lock_key(file: &Path) -> PathBuf {
    resolved_path(file).unwrap_or_else(|_| {
        let cwd = std::env::current_dir().unwrap_or_default();
        lexical_path(&cwd, file)
    })
}

impl Turn {
    /// Queues behind earlier holds.
    fn asked(files: &[PathBuf]) -> Self {
        let mut unique: Vec<PathBuf> = Vec::new();
        for file in files {
            let key = lock_key(file);
            if !unique.contains(&key) {
                unique.push(key);
            }
        }
        let mut held = table();
        held.made += 1;
        let id = held.made;
        for file in &unique {
            held.queues.entry(file.clone()).or_default().push_back(id);
        }
        Self { id, files: unique }
    }

    /// Waits until first in every file queue.
    fn reached(&self) -> impl Future<Output = ()> + '_ {
        poll_fn(move |cx| {
            let mut held = table();
            let first = self
                .files
                .iter()
                .all(|file| held.queues.get(file).and_then(VecDeque::front) == Some(&self.id));
            if first {
                held.wakers.remove(&self.id);
                Poll::Ready(())
            } else {
                held.wakers.insert(self.id, cx.waker().clone());
                Poll::Pending
            }
        })
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let mut held = table();
        held.wakers.remove(&self.id);
        let mut next = Vec::new();
        for file in &self.files {
            let Some(queue) = held.queues.get_mut(file) else {
                continue;
            };
            queue.retain(|id| *id != self.id);
            match queue.front() {
                Some(id) => next.push(*id),
                None => {
                    held.queues.remove(file);
                }
            }
        }
        let woken: Vec<Waker> = next
            .iter()
            .filter_map(|id| held.wakers.get(id).cloned())
            .collect();
        drop(held);
        for waker in woken {
            waker.wake();
        }
    }
}

impl PathLocks {
    pub fn new() -> Self {
        Self
    }

    /// Overlapping holds run in request order; drop releases the hold.
    pub fn hold<T, F, W>(
        &self,
        files: &[PathBuf],
        work: W,
    ) -> impl Future<Output = T> + use<T, F, W>
    where
        W: FnOnce() -> F,
        F: Future<Output = T>,
    {
        let turn = Turn::asked(files);
        async move {
            turn.reached().await;
            let value = work().await;
            drop(turn);
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Wake};

    use super::*;

    struct Count(AtomicUsize);

    impl Wake for Count {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn holds_on_one_file_run_in_ask_order() {
        let file = std::env::temp_dir().join(format!("nyaaai-locks-{}", std::process::id()));
        let order = Arc::new(Mutex::new(Vec::new()));
        let locks = PathLocks::new();
        let ran = |at: usize| {
            let order = Arc::clone(&order);
            move || async move { order.lock().expect("order").push(at) }
        };
        let mut first = Box::pin(locks.hold(std::slice::from_ref(&file), ran(1)));
        let mut second = Box::pin(locks.hold(std::slice::from_ref(&file), ran(2)));
        let count = Arc::new(Count(AtomicUsize::new(0)));
        let waker = Waker::from(Arc::clone(&count));
        let mut cx = Context::from_waker(&waker);
        assert!(second.as_mut().poll(&mut cx).is_pending());
        assert!(first.as_mut().poll(&mut cx).is_ready());
        assert_eq!(count.0.load(Ordering::SeqCst), 1);
        assert!(second.as_mut().poll(&mut cx).is_ready());
        assert_eq!(*order.lock().expect("order"), vec![1, 2]);
    }
}
