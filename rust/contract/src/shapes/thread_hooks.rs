//! Handwritten thread shape hooks.

use super::thread::KnownEntry;
use crate::json::{Object, Value};
use crate::shape::Shape;

pub const DAMAGED: &str = "damaged";

pub const KNOWN_KINDS: [&str; 15] = [
    "message",
    "step",
    "usage",
    "turnEnd",
    "notice",
    "skipped",
    "summary",
    "rotation",
    "restoredRead",
    "rewind",
    "redo",
    "cut",
    "uncut",
    "custom",
    DAMAGED,
];

fn kind_of(value: &Value) -> Option<&str> {
    value.as_object()?.get("kind")?.as_str()
}

fn decodes_known(value: &Value) -> bool {
    KnownEntry::decode(value).is_ok()
}

/// Wraps a known kind that fails its shape; unwraps one that decodes again.
pub fn entry_form(raw: &Value) -> Value {
    let Some(kind) = kind_of(raw) else {
        return raw.clone();
    };
    if !KNOWN_KINDS.contains(&kind) {
        return raw.clone();
    }
    if kind == DAMAGED
        && let Some(value) = raw.get("value")
        && kind_of(value) != Some(DAMAGED)
        && value.as_object().is_some()
        && decodes_known(value)
    {
        return value.clone();
    }
    if decodes_known(raw) {
        return raw.clone();
    }
    let mut wrapped = Object::new();
    wrapped.insert("kind", Value::from(DAMAGED));
    wrapped.insert("value", raw.clone());
    Value::Object(wrapped)
}
