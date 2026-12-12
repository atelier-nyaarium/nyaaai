//! A run's joined messages, and whether it takes more.

use std::sync::{Mutex, MutexGuard};

////////////////////////////////
//  Interfaces & Types

/// What a run does after a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// The cap ends the run; what waits trails it.
    Capped,
    /// Another step, after these messages.
    Goes(Vec<String>),
    /// Nothing more; sealed.
    Ended,
}

#[derive(Default)]
struct Held {
    /// Joined messages no step has taken, oldest first.
    waiting: Vec<String>,
    sealed: bool,
}

/// One lock over the list and its seal.
#[derive(Default)]
pub struct RunInbox(Mutex<Held>);

////////////////////////////////
//  Classes

impl RunInbox {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes more messages.
    pub fn open(&self) -> bool {
        !self.held().sealed
    }

    /// False once sealed.
    pub fn join(&self, id: String) -> bool {
        let mut held = self.held();
        if held.sealed {
            return false;
        }
        held.waiting.push(id);
        true
    }

    /// False once a step took it.
    pub fn withdraw(&self, id: &str) -> bool {
        let mut held = self.held();
        let Some(at) = held.waiting.iter().position(|each| each == id) else {
            return false;
        };
        held.waiting.remove(at);
        true
    }

    /// Decides the cap, the take and the close at once.
    pub fn next(&self, more: bool, at_cap: bool) -> Next {
        let mut held = self.held();
        let waits = !held.waiting.is_empty();
        if (more || waits) && at_cap {
            held.sealed = true;
            return Next::Capped;
        }
        if !more && !waits {
            held.sealed = true;
            return Next::Ended;
        }
        Next::Goes(std::mem::take(&mut held.waiting))
    }

    /// Leftovers trail the run.
    pub fn seal(&self) {
        self.held().sealed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> String {
        text.to_owned()
    }

    #[test]
    fn a_join_before_next_goes_and_one_after_an_end_is_refused() {
        let inbox = RunInbox::default();
        assert!(inbox.join(id("m1")));
        assert_eq!(inbox.next(false, false), Next::Goes(vec![id("m1")]));
        assert_eq!(inbox.next(false, false), Next::Ended);
        assert!(!inbox.join(id("m2")));
        assert!(!inbox.withdraw("m2"));
    }

    #[test]
    fn at_the_cap_a_waiting_join_seals_and_trails() {
        let inbox = RunInbox::default();
        assert_eq!(inbox.next(true, false), Next::Goes(Vec::new()));
        assert!(inbox.join(id("m1")));
        assert_eq!(inbox.next(false, true), Next::Capped);
        assert!(!inbox.join(id("m2")));
        assert!(inbox.withdraw("m1"));
    }

    #[test]
    fn at_the_cap_with_nothing_left_ends() {
        let inbox = RunInbox::default();
        assert_eq!(inbox.next(false, true), Next::Ended);
        assert!(!inbox.open());
    }

    #[test]
    fn a_seal_keeps_what_waits_and_refuses_more() {
        let inbox = RunInbox::default();
        assert!(inbox.join(id("m1")));
        inbox.seal();
        assert!(!inbox.join(id("m2")));
        assert!(inbox.withdraw("m1"));
    }
}
