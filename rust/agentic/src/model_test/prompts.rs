//! Check prompts and schema.

use std::sync::LazyLock;

use nyaaai_contract::json::{Record, Value, parse_json};
use nyaaai_contract::pattern::Pattern;
use nyaaai_contract::shapes::conversation::PromptSection;

use super::listings::OCEAN_SCHEMA;
use crate::prompts::{TESTER_CACHE_SAMPLE, TESTER_SYSTEM, tester_cache_opening};

////////////////////////////////
//  Constants

/// Recovery answer pattern.
pub static RECOVERED: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::compile("\\bbar\\b", "i").expect("a fixed pattern compiles"));

/// Ocean answer pattern.
pub static OCEANIC: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::compile("ocean", "i").expect("a fixed pattern compiles"));

/// Cache follow-up prompts.
pub const CACHE_QUESTIONS: [&str; 5] =
    ["retry", "lost", "recoverCrash", "scheduleReattach", "quiet"];

/// Ocean response schema.
pub static OCEAN: LazyLock<Record<Value>> = LazyLock::new(|| match parse_json(OCEAN_SCHEMA) {
    Some(Value::Object(object)) => object,
    _ => panic!("the ocean schema is a JSON object"),
});

////////////////////////////////
//  Functions & Helpers

/// Host-free tester system prompt.
pub fn tester_system() -> Vec<PromptSection> {
    vec![PromptSection {
        title: "Instructions".to_owned(),
        body: TESTER_SYSTEM.to_owned(),
    }]
}

/// Session-specific cache isolation.
pub fn cache_opening(session: &str) -> String {
    tester_cache_opening(session, TESTER_CACHE_SAMPLE)
}

pub fn oceanic(answer: Option<&Value>) -> bool {
    let Some(Value::Object(held)) = answer else {
        return false;
    };
    let (Some(Value::String(_)), Some(Value::String(response)), Some(Value::Number(number))) = (
        held.get("mood"),
        held.get("response"),
        held.get("favoriteNumber"),
    ) else {
        return false;
    };
    *number == 42.0 && OCEANIC.test(response)
}
