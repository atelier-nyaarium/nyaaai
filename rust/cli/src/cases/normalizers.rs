//! Generated from the case groups by scripts/contract.ts. Do not edit.

use nyaaai_contract::json::Value;
use nyaaai_contract::shape::Refused;

/// Normalizes a value as a shape of a set. None for an unknown set or shape.
pub fn normalize(set: &str, shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    match set {
        "frames" => nyaaai_contract::shapes::frames::normalize(shape, value),
        "tree" => nyaaai_testkit::tree_shapes::normalize(shape, value),
        "sessionCut" => nyaaai_contract::shapes::session_cut::normalize(shape, value),
        "conversation" => nyaaai_contract::shapes::conversation::normalize(shape, value),
        "handoff" => nyaaai_contract::shapes::handoff::normalize(shape, value),
        "thread" => nyaaai_contract::shapes::thread::normalize(shape, value),
        "history" => nyaaai_contract::shapes::history::normalize(shape, value),
        "threadEvent" => nyaaai_contract::shapes::thread_event::normalize(shape, value),
        "sessions" => nyaaai_contract::shapes::sessions::normalize(shape, value),
        "provider" => nyaaai_contract::shapes::provider::normalize(shape, value),
        "model" => nyaaai_contract::shapes::model::normalize(shape, value),
        "step" => nyaaai_contract::shapes::step::normalize(shape, value),
        "usage" => nyaaai_contract::shapes::usage::normalize(shape, value),
        "settings" => nyaaai_contract::shapes::settings::normalize(shape, value),
        "health" => nyaaai_contract::shapes::health::normalize(shape, value),
        "reminder" => nyaaai_contract::shapes::reminder::normalize(shape, value),
        "files" => nyaaai_contract::shapes::files::normalize(shape, value),
        "shell" => nyaaai_contract::shapes::shell::normalize(shape, value),
        "sources" => nyaaai_contract::shapes::sources::normalize(shape, value),
        "lifecycle" => nyaaai_contract::shapes::lifecycle::normalize(shape, value),
        "tool" => nyaaai_contract::shapes::tool::normalize(shape, value),
        "torture" => nyaaai_testkit::torture_shapes::normalize(shape, value),
        "trace" => nyaaai_testkit::trace_shapes::normalize(shape, value),
        _ => None,
    }
}
