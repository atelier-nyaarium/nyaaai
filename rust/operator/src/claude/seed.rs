//! Claude Code session files from handoffs.

use nyaaai_contract::handoff::{SeedKind, seed_title, seed_turns};
use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::text::text_length;
use nyaaai_contract::time::{Clock, iso_time};

use super::session_row::is_file_name;

pub struct ClaudeSeedOptions<'a> {
    /// Claude Code takes UUIDs only.
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
    /// The new session's folder.
    pub folder: &'a str,
}

pub struct ClaudeSeed {
    pub session_id: String,
    /// The session file's text.
    pub text: String,
}

/// Versions the file is proven on.
pub const CLAUDE_SEED_VERSIONS: &[&str] = &["2.1.335", "2.1.336"];

/// A longer name ends in an unknown hash.
const PROJECT_NAME_MAX: usize = 200;

fn is_plain(unit: u16) -> bool {
    let byte = unit as u32;
    (u32::from(b'a')..=u32::from(b'z')).contains(&byte)
        || (u32::from(b'A')..=u32::from(b'Z')).contains(&byte)
        || (u32::from(b'0')..=u32::from(b'9')).contains(&byte)
}

/// A resolved folder's session file, below `projects`; absent when the place is not known.
pub fn claude_session_place(folder: &str, session_id: &str) -> Option<String> {
    if text_length(folder) > PROJECT_NAME_MAX || !is_file_name(session_id) {
        return None;
    }
    let mut name = String::new();
    for unit in folder.encode_utf16() {
        if is_plain(unit) {
            name.push(char::from_u32(u32::from(unit)).unwrap_or('-'));
        } else {
            name.push('-');
        }
    }
    Some(format!("{name}/{session_id}.jsonl"))
}

/// Rows chained by parent, in order.
struct Rows<'a> {
    options: &'a ClaudeSeedOptions<'a>,
    session_id: &'a str,
    timestamp: Option<String>,
    parent_uuid: Option<String>,
    rows: Vec<Value>,
}

impl Rows<'_> {
    fn push(&mut self, kind: &str, content: Value, summary: bool) {
        let uuid = self.options.ids.new_id();
        let mut row = Object::new();
        row.insert("type", Value::from(kind));
        row.insert("uuid", Value::from(uuid.as_str()));
        row.insert(
            "parentUuid",
            self.parent_uuid.take().map_or(Value::Null, Value::from),
        );
        row.insert("sessionId", Value::from(self.session_id));
        row.insert_some("timestamp", self.timestamp.clone().map(Value::from));
        row.insert("cwd", Value::from(self.options.folder));
        if summary {
            row.insert("isCompactSummary", Value::Bool(true));
        }
        let mut held = Object::new();
        held.insert("role", Value::from(kind));
        held.insert("content", content);
        row.insert("message", Value::Object(held));
        self.rows.push(Value::Object(row));
        self.parent_uuid = Some(uuid);
    }
}

fn text_part(text: &str) -> Value {
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    Value::Object(part)
}

/// Past calls are `tool_use` parts, each answered in the next row. Ends on an answer.
pub fn claude_seed(handoff: &Handoff, options: &ClaudeSeedOptions<'_>) -> ClaudeSeed {
    let session_id = options.ids.new_id();
    let mut rows = Rows {
        options,
        session_id: &session_id,
        timestamp: iso_time(options.clock.now_ms()),
        parent_uuid: None,
        rows: Vec::new(),
    };
    for turn in seed_turns(handoff) {
        if turn.kind != SeedKind::Answer {
            let summary = turn.kind == SeedKind::Opening;
            rows.push("user", Value::from(turn.text.as_str()), summary);
            continue;
        }
        let ids: Vec<String> = turn.calls.iter().map(|_| options.ids.new_id()).collect();
        let mut parts: Vec<Value> = Vec::new();
        if !turn.text.is_empty() {
            parts.push(text_part(&turn.text));
        }
        for (call, id) in turn.calls.iter().zip(&ids) {
            let mut part = Object::new();
            part.insert("type", Value::from("tool_use"));
            part.insert("id", Value::from(id.as_str()));
            part.insert("name", Value::from(call.name.as_str()));
            part.insert("input", Value::Object(call.input.clone()));
            parts.push(Value::Object(part));
        }
        rows.push("assistant", Value::Array(parts), false);
        if turn.calls.is_empty() {
            continue;
        }
        let results = turn
            .calls
            .iter()
            .zip(&ids)
            .map(|(call, id)| {
                let mut part = Object::new();
                part.insert("type", Value::from("tool_result"));
                part.insert("tool_use_id", Value::from(id.as_str()));
                part.insert("content", Value::from(call.result.as_str()));
                if call.failed {
                    part.insert("is_error", Value::Bool(true));
                }
                Value::Object(part)
            })
            .collect();
        rows.push("user", Value::Array(results), false);
    }
    let mut rows = rows.rows;
    let mut title = Object::new();
    title.insert("type", Value::from("custom-title"));
    title.insert("customTitle", Value::from(seed_title(handoff)));
    title.insert("sessionId", Value::from(session_id.as_str()));
    rows.push(Value::Object(title));
    ClaudeSeed {
        session_id,
        text: rows
            .iter()
            .map(|row| format!("{}\n", stringify_json(row)))
            .collect(),
    }
}
