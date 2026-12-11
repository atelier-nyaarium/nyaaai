//! What a Codex rollout file holds that its app server does not list.

use std::collections::HashMap;

use nyaaai_contract::json::{Object, Value, parse_json};

use crate::handoff_reader::{row_of, rows_of, text_of_key};

/// A message the model sees, by the line it is on.
pub struct CodexMessage {
    pub at: i64,
    /// The turn it names; an injected one names no turn of the thread.
    pub turn: String,
    pub role: CodexRole,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodexRole {
    User,
    Assistant,
}

pub struct CodexRollout {
    pub messages: Vec<CodexMessage>,
    /// The line each turn starts on.
    pub turns: HashMap<String, i64>,
}

/// Only a line with one of these is parsed.
const MESSAGE_MARK: &str = "\"retained_source\"";
const TURN_MARK: &str = "\"task_started\"";

fn message_of(payload: Option<&Object>, source: Option<&Value>, at: i64) -> Vec<CodexMessage> {
    let role = payload
        .and_then(|payload| payload.get("role"))
        .and_then(Value::as_str);
    let turn = source
        .and_then(Value::as_object)
        .and_then(|source| source.get("id"))
        .and_then(Value::as_object)
        .and_then(|source| source.get("turn_id"))
        .and_then(Value::as_str);
    if payload
        .and_then(|payload| payload.get("type"))
        .and_then(Value::as_str)
        != Some("message")
    {
        return Vec::new();
    }
    let Some(turn) = turn else {
        return Vec::new();
    };
    let role = match role {
        Some("user") => CodexRole::User,
        Some("assistant") => CodexRole::Assistant,
        _ => return Vec::new(),
    };
    let text = rows_of(payload.and_then(|payload| payload.get("content")))
        .into_iter()
        .filter(|part| {
            text_of_key(part, "type") == Some("input_text")
                || text_of_key(part, "type") == Some("output_text")
        })
        .map(|part| text_of_key(part, "text").unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    vec![CodexMessage {
        at,
        turn: turn.to_owned(),
        role,
        text,
    }]
}

/// Its messages and where each turn starts. A line that does not read is passed over.
pub fn codex_rollout(lines: &[String]) -> CodexRollout {
    let mut rollout = CodexRollout {
        messages: Vec::new(),
        turns: HashMap::new(),
    };
    let mut at: i64 = -1;
    for line in lines {
        at += 1;
        if !line.contains(MESSAGE_MARK) && !line.contains(TURN_MARK) {
            continue;
        }
        let parsed = parse_json(line);
        let row = row_of(parsed.as_ref());
        let payload = row
            .and_then(|row| row.get("payload"))
            .and_then(Value::as_object);
        if row.and_then(|row| row.get("type")).and_then(Value::as_str) == Some("response_item") {
            let source = row
                .and_then(|row| row.get("metadata"))
                .and_then(Value::as_object)
                .and_then(|metadata| metadata.get("retained_source"));
            rollout.messages.extend(message_of(payload, source, at));
        }
        let turn = payload
            .and_then(|payload| payload.get("turn_id"))
            .and_then(Value::as_str);
        if row.and_then(|row| row.get("type")).and_then(Value::as_str) == Some("event_msg")
            && payload
                .and_then(|payload| payload.get("type"))
                .and_then(Value::as_str)
                == Some("task_started")
            && let Some(turn) = turn
            && !rollout.turns.contains_key(turn)
        {
            rollout.turns.insert(turn.to_owned(), at);
        }
    }
    rollout
}

/// The messages no listed turn holds: a seed's, and a rebuild's.
pub fn codex_injected(rollout: &CodexRollout, turns: &[String]) -> Vec<CodexMessage> {
    rollout
        .messages
        .iter()
        .filter(|message| !turns.contains(&message.turn))
        .map(|message| CodexMessage {
            at: message.at,
            turn: message.turn.clone(),
            role: message.role,
            text: message.text.clone(),
        })
        .collect()
}
