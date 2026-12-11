//! An OpenCode session compacted under its own id: where it cuts, the clone a summary is asked of, and the export with the summary in.

use std::collections::HashMap;

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, canonical_json, parse_json, stringify_json};
use nyaaai_contract::text::utf8_length;
use nyaaai_contract::time::Clock;

use crate::handoff_reader::{row_of, rows_of, text_at, text_of_key};

pub struct OpenCodeCut {
    /// The first message kept.
    pub keep_id: String,
    /// What the model still saw above it, oldest first.
    pub above: Vec<Object>,
    /// `provider/id` of the last reply.
    pub model: Option<String>,
}

pub struct OpenCodeCompactPorts<'a> {
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
}

pub struct OpenCodeStanding {
    pub at: i64,
    pub from: usize,
}

/// Where the model's view starts: the last completed compaction `at`, and the first message it kept. No compaction: `at` is -1 and `from` 0.
pub fn open_code_standing(messages: &[&Object]) -> OpenCodeStanding {
    let at = messages.iter().rposition(|message| {
        text_of_key(message, "type") == Some("compaction")
            && text_of_key(message, "status") == Some("completed")
    });
    let Some(at) = at else {
        return OpenCodeStanding { at: -1, from: 0 };
    };
    let keep = text_at(messages[at].get("metadata"), "keepID");
    let kept = keep.and_then(|keep| {
        messages
            .iter()
            .position(|message| text_of_key(message, "id") == Some(keep))
    });
    let at_number = i64::try_from(at).unwrap_or(i64::MAX);
    let kept_number = kept.map_or(-1, |kept| i64::try_from(kept).unwrap_or(i64::MAX));
    let from = if kept_number < 0 || kept_number > at_number {
        at
    } else {
        usize::try_from(kept_number).unwrap_or(0)
    };
    OpenCodeStanding {
        at: at_number,
        from,
    }
}

pub fn open_code_bytes(messages: &[&Object]) -> usize {
    let held: Vec<Value> = messages
        .iter()
        .map(|message| Value::Object((*message).clone()))
        .collect();
    utf8_length(&canonical_json(&Value::Array(held)))
}

/// The cut of an export: the earliest message of the person's whose tail fits `keepBytes`, else the last one.
/// Undefined: nothing new stands above it, a message there has no id, or a revert is pending.
pub fn open_code_cut(text: &str, keep_bytes: u64) -> Option<OpenCodeCut> {
    let parsed = parse_json(text)?;
    let file = row_of(Some(&parsed))?;
    if row_of(file.get("info"))
        .and_then(|info| info.get("revert"))
        .is_some()
    {
        return None;
    }
    let messages = rows_of(file.get("messages"));
    let standing = open_code_standing(&messages);
    let mine: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(index, message)| {
            i64::try_from(*index).unwrap_or(i64::MAX) > standing.at
                && text_of_key(message, "type") == Some("user")
        })
        .map(|(index, _)| index)
        .collect();
    let cut = mine
        .iter()
        .copied()
        .find(|index| {
            u64::try_from(open_code_bytes(&messages[*index..])).unwrap_or(u64::MAX) <= keep_bytes
        })
        .or_else(|| mine.last().copied())?;
    let keep_id = text_of_key(messages[cut], "id")?;
    if i64::try_from(cut).unwrap_or(i64::MAX) <= standing.at + 1 {
        return None;
    }
    let reply = messages
        .iter()
        .rev()
        .find(|message| text_of_key(message, "type") == Some("assistant"))?;
    let provider = text_at(reply.get("model"), "providerID");
    let id = text_at(reply.get("model"), "id");
    Some(OpenCodeCut {
        keep_id: keep_id.to_owned(),
        above: messages[standing.from..cut]
            .iter()
            .map(|message| (*message).clone())
            .collect(),
        model: id.map(|id| match provider {
            Some(provider) => format!("{provider}/{id}"),
            None => id.to_owned(),
        }),
    })
}

/// Text for `opencode session import`: the messages above the cut as a session of their own. Every id is new, since a message id is taken across sessions.
pub fn open_code_clone(text: &str, cut: &OpenCodeCut, ids: &dyn Ids) -> String {
    let parsed = parse_json(text);
    let info = row_of(parsed.as_ref())
        .and_then(|file| row_of(file.get("info")))
        .cloned()
        .unwrap_or_default();
    let mut renamed: HashMap<String, String> = HashMap::new();
    let mut messages: Vec<Object> = Vec::new();
    for message in &cut.above {
        let id = format!("msg_{}", ids.new_id());
        if let Some(was) = text_of_key(message, "id") {
            renamed.insert(was.to_owned(), id.clone());
        }
        let mut next = message.clone();
        next.insert("id", Value::from(id));
        messages.push(next);
    }
    let mut session = info;
    session.insert("id", Value::from(format!("ses_{}", ids.new_id())));
    let mapped: Vec<Value> = messages
        .into_iter()
        .map(|message| {
            let keep = text_at(message.get("metadata"), "keepID");
            let kept = keep.and_then(|keep| renamed.get(keep));
            let Some(kept) = kept else {
                return Value::Object(message);
            };
            let mut metadata = row_of(message.get("metadata")).cloned().unwrap_or_default();
            metadata.insert("keepID", Value::from(kept.as_str()));
            let mut next = message;
            next.insert("metadata", Value::Object(metadata));
            Value::Object(next)
        })
        .collect();
    let mut file = Object::new();
    file.insert("info", Value::Object(session));
    file.insert("messages", Value::Array(mapped));
    stringify_json(&Value::Object(file))
}

/// What an OpenCode clone's compaction came to.
pub enum OpenCodeSummary {
    Summary(String),
    Failed,
    Pending,
}

/// What OpenCode's own compaction left in a clone's export, past the `standing` messages the clone began with.
/// The summary once completed; `failed` when it ended any other way; undefined while it runs.
pub fn open_code_summary(text: &str, standing: usize) -> OpenCodeSummary {
    let parsed = parse_json(text);
    let messages = rows_of(parsed.as_ref().and_then(|file| file.get("messages")));
    let since: Vec<&Object> = messages.into_iter().skip(standing).collect();
    let Some(at) = since
        .iter()
        .position(|message| text_of_key(message, "type") == Some("compaction"))
    else {
        return OpenCodeSummary::Pending;
    };
    let made = since[at];
    let summary = text_of_key(made, "summary");
    let status = text_of_key(made, "status");
    if status == Some("completed") && summary.is_some_and(|summary| !summary.is_empty()) {
        return OpenCodeSummary::Summary(summary.unwrap_or("").to_owned());
    }
    let ended = status == Some("completed")
        || since[at + 1..]
            .iter()
            .any(|message| text_of_key(message, "type") == Some("idle"));
    if ended {
        OpenCodeSummary::Failed
    } else {
        OpenCodeSummary::Pending
    }
}

/// The export with `summary` in as OpenCode's own compaction message, after everything, keeping from the cut.
pub fn open_code_compacted(
    text: &str,
    cut: &OpenCodeCut,
    summary: &str,
    ports: &OpenCodeCompactPorts<'_>,
) -> String {
    let parsed = parse_json(text);
    let file = row_of(parsed.as_ref()).cloned().unwrap_or_default();
    let mut messages: Vec<Value> = rows_of(file.get("messages"))
        .into_iter()
        .map(|message| Value::Object(message.clone()))
        .collect();
    let mut metadata = Object::new();
    metadata.insert("keepID", Value::from(cut.keep_id.as_str()));
    let mut time = Object::new();
    time.insert("created", Value::Number(ports.clock.now_ms() as f64));
    let mut compaction = Object::new();
    compaction.insert("id", Value::from(format!("msg_{}", ports.ids.new_id())));
    compaction.insert("type", Value::from("compaction"));
    compaction.insert("metadata", Value::Object(metadata));
    compaction.insert("time", Value::Object(time));
    compaction.insert("status", Value::from("completed"));
    compaction.insert("reason", Value::from("manual"));
    compaction.insert("summary", Value::from(summary));
    messages.push(Value::Object(compaction));
    let mut out = file;
    out.insert("messages", Value::Array(messages));
    stringify_json(&Value::Object(out))
}
