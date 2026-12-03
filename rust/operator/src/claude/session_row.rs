//! Claude Code session rows.

use nyaaai_contract::json::{Object, Value, parse_json};

/// Text of a string key.
pub fn text_of_key<'a>(row: &'a Object, key: &str) -> Option<&'a str> {
    row.get(key).and_then(Value::as_str)
}

/// Reads a true flag.
pub fn is_true(row: &Object, key: &str) -> bool {
    row.get(key).and_then(Value::as_bool) == Some(true)
}

/// Parses one LF row.
pub fn parse_row(text: &str) -> Option<Object> {
    match parse_json(text)? {
        Value::Object(row) => Some(row),
        _ => None,
    }
}

/// A compaction row.
pub fn is_boundary(row: &Object) -> bool {
    text_of_key(row, "type") == Some("system")
        && text_of_key(row, "subtype") == Some("compact_boundary")
}

fn content_of(row: &Object) -> Option<&Value> {
    row.get("message")
        .and_then(|message| message.get("content"))
}

/// Object parts of a message.
pub fn parts_of(row: &Object) -> Vec<&Value> {
    match content_of(row) {
        Some(Value::Array(parts)) => parts
            .iter()
            .filter(|part| matches!(part, Value::Object(_) | Value::Array(_)))
            .collect(),
        _ => Vec::new(),
    }
}

/// Tool parts, by row kind.
pub struct CallParts<'a> {
    pub opened: Vec<&'a Value>,
    pub answered: Vec<&'a Value>,
}

fn held_parts<'a>(row: &'a Object, kind: &str, key: &str) -> Vec<&'a Value> {
    parts_of(row)
        .into_iter()
        .filter(|part| part.get("type").and_then(Value::as_str) == Some(kind))
        .filter(|part| part.get(key).and_then(Value::as_str).is_some())
        .collect()
}

/// Excludes request-log duplicates.
pub fn call_parts_of(row: &Object) -> CallParts<'_> {
    CallParts {
        opened: if text_of_key(row, "type") == Some("assistant") {
            held_parts(row, "tool_use", "id")
        } else {
            Vec::new()
        },
        answered: if text_of_key(row, "type") == Some("user") {
            held_parts(row, "tool_result", "tool_use_id")
        } else {
            Vec::new()
        },
    }
}

/// Call ids, by row kind.
pub struct Calls<'a> {
    pub opened: Vec<&'a str>,
    pub answered: Vec<&'a str>,
}

fn part_ids<'a>(parts: Vec<&'a Value>, key: &str) -> Vec<&'a str> {
    parts
        .into_iter()
        .filter_map(|part| part.get(key).and_then(Value::as_str))
        .collect()
}

pub fn calls_of(row: &Object) -> Calls<'_> {
    let held = call_parts_of(row);
    Calls {
        opened: part_ids(held.opened, "id"),
        answered: part_ids(held.answered, "tool_use_id"),
    }
}

/// Text of a `tool_result` part.
pub fn result_text(part: &Value) -> String {
    let parts = match part.get("content") {
        Some(Value::String(text)) => return text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .filter(|item| matches!(item, Value::Object(_) | Value::Array(_)))
            .collect::<Vec<&Value>>(),
        _ => Vec::new(),
    };
    let texts: Vec<&str> = parts
        .iter()
        .map(|part| part.get("text").and_then(Value::as_str).unwrap_or(""))
        .collect();
    texts.join("\n")
}

pub fn text_of(row: &Object) -> Option<String> {
    if let Some(Value::String(content)) = content_of(row) {
        return Some(content.clone());
    }
    let parts = parts_of(row);
    let answers = |part: &&Value| part.get("type").and_then(Value::as_str) == Some("tool_result");
    if parts.is_empty() || parts.iter().any(answers) {
        return None;
    }
    let texts: Vec<&str> = parts
        .iter()
        .map(|part| part.get("text").and_then(Value::as_str).unwrap_or(""))
        .collect();
    Some(texts.join("\n"))
}

/// Queued prompt text.
pub fn absorbed_text(row: &Object) -> Option<String> {
    if text_of_key(row, "type") != Some("attachment") {
        return None;
    }
    let held = row.get("attachment")?;
    if held.get("type").and_then(Value::as_str) != Some("queued_command") {
        return None;
    }
    held.get("prompt")
        .and_then(Value::as_str)
        .map(str::to_owned)
}
