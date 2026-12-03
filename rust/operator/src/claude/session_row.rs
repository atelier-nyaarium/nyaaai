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

/// A session id names its file.
pub fn is_file_name(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\']) && id != "." && id != ".."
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

/// What a part without text says.
pub type Unsaid<'a> = &'a dyn Fn(&Value) -> String;

fn joined_text(parts: &[&Value], unsaid: Unsaid<'_>) -> String {
    let texts: Vec<String> = parts
        .iter()
        .map(|part| match part.get("text").and_then(Value::as_str) {
            Some(text) => text.to_owned(),
            None => unsaid(part),
        })
        .collect();
    texts.join("\n")
}

/// Text of a `tool_result` part.
pub fn result_text(part: &Value, unsaid: Unsaid<'_>) -> String {
    match part.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => {
            let parts: Vec<&Value> = items
                .iter()
                .filter(|item| matches!(item, Value::Object(_) | Value::Array(_)))
                .collect();
            joined_text(&parts, unsaid)
        }
        _ => String::new(),
    }
}

fn is_result(part: &Value) -> bool {
    part.get("type").and_then(Value::as_str) == Some("tool_result")
}

/// What stands beside any tool results.
pub fn beside_results(row: &Object, unsaid: Unsaid<'_>) -> Option<String> {
    if let Some(Value::String(content)) = content_of(row) {
        return Some(content.clone());
    }
    let mut parts = parts_of(row);
    parts.retain(|part| !is_result(part));
    (!parts.is_empty()).then(|| joined_text(&parts, unsaid))
}

pub fn text_of(row: &Object) -> Option<String> {
    if parts_of(row).into_iter().any(is_result) {
        return None;
    }
    beside_results(row, &|_| String::new())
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
