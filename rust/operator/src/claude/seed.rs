//! Claude Code session files from handoffs.

use nyaaai_contract::handoff::{SeedKind, seed_messages, seed_title};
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
pub const CLAUDE_SEED_VERSIONS: &[&str] = &["2.1.335"];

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

/// A user content value: text or one text part.
fn content_value(text: &str, said: bool) -> Value {
    if !said {
        return Value::from(text);
    }
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    Value::Array(vec![Value::Object(part)])
}

/// Ends on an answer.
pub fn claude_seed(handoff: &Handoff, options: &ClaudeSeedOptions<'_>) -> ClaudeSeed {
    let session_id = options.ids.new_id();
    let timestamp = iso_time(options.clock.now_ms());
    let mut parent_uuid: Option<String> = None;
    let mut rows: Vec<Value> = Vec::new();
    for message in seed_messages(handoff) {
        let uuid = options.ids.new_id();
        let said = message.kind == SeedKind::Answer;
        let mut row = Object::new();
        row.insert("type", Value::from(if said { "assistant" } else { "user" }));
        row.insert("uuid", Value::from(uuid.as_str()));
        row.insert(
            "parentUuid",
            parent_uuid.clone().map_or(Value::Null, Value::from),
        );
        row.insert("sessionId", Value::from(session_id.as_str()));
        row.insert_some("timestamp", timestamp.clone().map(Value::from));
        row.insert("cwd", Value::from(options.folder));
        match message.kind {
            SeedKind::Opening => row.insert("isCompactSummary", Value::Bool(true)),
            SeedKind::Calls => row.insert("isMeta", Value::Bool(true)),
            SeedKind::Message | SeedKind::Answer => {}
        }
        let mut held = Object::new();
        held.insert("role", Value::from(if said { "assistant" } else { "user" }));
        held.insert("content", content_value(&message.text, said));
        row.insert("message", Value::Object(held));
        rows.push(Value::Object(row));
        parent_uuid = Some(uuid);
    }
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
