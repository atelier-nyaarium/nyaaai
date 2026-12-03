//! Conversation record cases.

use nyaaai_agentic::thread::apply::apply_event;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

/// The empty thread `t1`.
fn empty() -> Thread {
    Thread {
        id: "t1".to_owned(),
        title: String::new(),
        titled_by: None,
        model: None,
        effort: None,
        created_at: 0.0,
        last_activity: 0.0,
        branched_from: None,
        converted_from: None,
        runs: Vec::new(),
        entries: Vec::new(),
        slots: None,
    }
}

/// Each event in turn; a refused one is listed by its place.
pub fn apply(input: ThreadApplyInput) -> Outcome<ThreadApplyResult> {
    let mut thread = input.thread.unwrap_or_else(empty);
    let mut refused = Vec::new();
    for (at, event) in input.events.into_iter().enumerate() {
        if let Err(refusal) = apply_event(&mut thread, event) {
            refused.push(ThreadApplyResultRefusedItem {
                at: at as u64,
                refusal,
            });
        }
    }
    Ok(ThreadApplyResult { thread, refused })
}
