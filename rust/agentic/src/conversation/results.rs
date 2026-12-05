//! How much of a step a tool's results may fill, and the cut that keeps one inside its room.

use std::borrow::Cow;

use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::conversation::ToolAnswer;
use nyaaai_contract::shapes::thread::CallEffect;
use nyaaai_contract::shapes::thread_event::ThreadEventToolResult;
use nyaaai_contract::text::{head_of, text_length};

use super::budget::{Budget, TokenEstimator, budget_of};
use crate::prompts::result_cut;

////////////////////////////////
//  Interfaces & Types

/// A tool's answer as a run or a host lands it.
pub trait Answered {
    /// Its result's text and its effect.
    fn parts(&mut self) -> (&mut String, &mut Option<CallEffect>);
}

impl Answered for ToolAnswer {
    fn parts(&mut self) -> (&mut String, &mut Option<CallEffect>) {
        (&mut self.result.text, &mut self.effect)
    }
}

impl Answered for ThreadEventToolResult {
    fn parts(&mut self) -> (&mut String, &mut Option<CallEffect>) {
        (&mut self.result.text, &mut self.effect)
    }
}

/// A text held to its room, and how much of it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cut<'a> {
    pub text: Cow<'a, str>,
    /// The head's length.
    pub shown: usize,
}

////////////////////////////////
//  Constants

/// Of the pool, what one step's results may fill together.
pub const RESULT_SHARE: f64 = 0.25;

////////////////////////////////
//  Functions & Helpers

/// Characters one step's results may fill.
pub fn step_share_of(budget: &Budget, estimator: &TokenEstimator) -> usize {
    estimator.chars_of((budget.pool_tokens * RESULT_SHARE).floor()) as usize
}

/// The share of the default window: the room of a result whose model is unknown.
pub fn result_ceiling() -> usize {
    step_share_of(&budget_of(None), &TokenEstimator::new())
}

/// The head that fits `room` with the marker after it; the marker alone when no head fits.
pub fn cut_text(text: &str, room: usize) -> Cut<'_> {
    let total = text_length(text);
    if total <= room {
        return Cut {
            text: Cow::Borrowed(text),
            shown: total,
        };
    }
    let marker = |shown: usize| result_cut(&number_text(shown as f64), &number_text(total as f64));
    // The marker for `room` is at least as long as the one for any shorter head.
    let head = head_of(text, room.saturating_sub(text_length(&marker(room)) + 1));
    let shown = text_length(head);
    Cut {
        text: Cow::Owned(if shown == 0 {
            marker(0)
        } else {
            format!("{head}\n{}", marker(shown))
        }),
        shown,
    }
}

/// A cut result keeps what it changed and drops what it claims was shown. Answers how much shows.
pub fn cut_answer<A: Answered>(mut answer: A, room: usize) -> (A, usize) {
    let (text, effect) = answer.parts();
    let Cut { text: cut, shown } = cut_text(text, room);
    let cut = match cut {
        Cow::Owned(cut) if cut != *text => cut,
        _ => return (answer, shown),
    };
    *text = cut;
    match effect {
        Some(CallEffect::Held(_)) => {}
        Some(CallEffect::Written(written)) => written.views = None,
        _ => *effect = None,
    }
    (answer, shown)
}

/// A result a host lands itself, held to the ceiling.
pub fn late_cut<A: Answered>(answer: A) -> A {
    cut_answer(answer, result_ceiling()).0
}

/// Rooms for results landing together: each one that fits an even part stays whole, the rest share what is left.
pub fn shared_rooms(lengths: &[usize], left: usize) -> Vec<usize> {
    let mut rooms = vec![0; lengths.len()];
    let mut open: Vec<usize> = (0..lengths.len()).collect();
    let mut rest = left;
    while !open.is_empty() {
        let even = rest / open.len();
        let fits: Vec<usize> = open
            .iter()
            .copied()
            .filter(|&index| lengths[index] <= even)
            .collect();
        if fits.is_empty() {
            for &index in &open {
                rooms[index] = even;
            }
            break;
        }
        for &index in &fits {
            rooms[index] = lengths[index];
            rest -= lengths[index];
        }
        open.retain(|index| !fits.contains(index));
    }
    rooms
}
