//! A Copilot session compacted under its own id: where its events cut, and the events with a summary in.

use std::collections::HashMap;

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, parse_json, stringify_json};
use nyaaai_contract::text::utf8_length;
use nyaaai_contract::time::{Clock, iso_time};

use crate::handoff_reader::{row_of, text_at, text_of_key};

pub struct CopilotCut {
    /// The first event that leaves: the first message of the person's the model still sees.
    pub from: usize,
    /// The first event kept.
    pub keep: usize,
}

pub struct CopilotCompactPorts<'a> {
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
}

/// After one, the model sees nothing of what is above it but its summary.
const STARTS_OVER: &[&str] = &["session.compaction_complete", "session.context_cleared"];

fn rows_of(lines: &[String]) -> Vec<Option<Object>> {
    lines
        .iter()
        .map(|line| row_of(parse_json(line).as_ref()).cloned())
        .collect()
}

fn kind_of(row: &Option<Object>) -> Option<&str> {
    row.as_ref().and_then(|row| text_of_key(row, "type"))
}

/// The cut of a session's events: the earliest message of the person's whose tail fits `keep_bytes`, else the last one.
/// What led to the kept message since the session last shut down stays with it.
/// Undefined: nothing of the person's stands above it, or the first kept event does not read.
pub fn copilot_cut(lines: &[String], keep_bytes: u64) -> Option<CopilotCut> {
    let rows = rows_of(lines);
    let over = rows
        .iter()
        .rposition(|row| STARTS_OVER.contains(&kind_of(row).unwrap_or("")));
    let mine: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(index, row)| {
            over.is_none_or(|over| *index > over) && kind_of(row) == Some("user.message")
        })
        .map(|(index, _)| index)
        .collect();
    let from = *mine.first()?;
    let mut tails = vec![0u64; lines.len()];
    let mut tail: u64 = 0;
    for index in (from..lines.len()).rev() {
        tail = tail
            .saturating_add(u64::try_from(utf8_length(&lines[index])).unwrap_or(u64::MAX))
            .saturating_add(1);
        tails[index] = tail;
    }
    let cut = mine
        .iter()
        .copied()
        .find(|index| tails[*index] <= keep_bytes)
        .or_else(|| mine.last().copied())
        .unwrap_or(from);
    // A summary with no answer below it is already all that stands above.
    if !rows[from..cut]
        .iter()
        .any(|row| kind_of(row) == Some("assistant.message"))
    {
        return None;
    }
    let ended = rows[from..cut]
        .iter()
        .rposition(|row| kind_of(row) == Some("session.shutdown"));
    let keep = ended.map_or(cut, |ended| from + ended + 1);
    if rows.get(keep).is_none_or(|row| row.is_none()) {
        return None;
    }
    Some(CopilotCut { from, keep })
}

/// The events with `summary` in as a message of the person's, where the cut's events were.
/// The message follows the event before it, and the first kept event follows the message.
/// A kept count of a request leaves, since it counted what left; what followed it follows what it followed.
pub fn copilot_compacted(
    lines: &[String],
    cut: &CopilotCut,
    summary: &str,
    ports: &CopilotCompactPorts<'_>,
) -> Vec<String> {
    let id = ports.ids.new_id();
    let before = if cut.from == 0 {
        None
    } else {
        text_at(parse_json(&lines[cut.from - 1]).as_ref(), "id").map(str::to_owned)
    };
    let mut message = Object::new();
    message.insert("type", Value::from("user.message"));
    let mut data = Object::new();
    data.insert("content", Value::from(summary));
    message.insert("data", Value::Object(data));
    message.insert("id", Value::from(id.as_str()));
    message.insert_some("timestamp", iso_time(ports.clock.now_ms()).map(Value::from));
    message.insert(
        "parentId",
        before.as_deref().map_or(Value::Null, Value::from),
    );
    // A count that left, to what it followed.
    let mut left: HashMap<String, Option<Value>> = HashMap::new();
    let mut kept: Vec<String> = Vec::new();
    for (index, line) in lines[cut.keep..].iter().enumerate() {
        let row = row_of(parse_json(line).as_ref()).cloned();
        let parent = if index == 0 {
            Some(Value::from(id.as_str()))
        } else {
            row.as_ref().and_then(|row| row.get("parentId").cloned())
        };
        let follows = match &parent {
            Some(Value::String(text)) if left.contains_key(text) => {
                left.get(text).cloned().unwrap_or(None)
            }
            other => other.clone(),
        };
        if let Some(row) = &row
            && text_of_key(row, "type") == Some("session.usage_record")
        {
            if let Some(own) = text_of_key(row, "id") {
                left.insert(own.to_owned(), follows);
            }
            continue;
        }
        let same = follows == row.as_ref().and_then(|row| row.get("parentId").cloned());
        if row.is_none() || same {
            kept.push(line.clone());
            continue;
        }
        let mut next = row.unwrap_or_default();
        if let Some(value) = follows {
            next.insert("parentId", value);
        } else {
            let mut rebuilt = Object::new();
            for (key, value) in next.iter() {
                if key != "parentId" {
                    rebuilt.insert(key, value.clone());
                }
            }
            next = rebuilt;
        }
        kept.push(stringify_json(&Value::Object(next)));
    }
    let mut out: Vec<String> = lines[..cut.from].to_vec();
    out.push(stringify_json(&Value::Object(message)));
    out.extend(kept);
    out
}
