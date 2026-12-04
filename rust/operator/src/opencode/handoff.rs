//! OpenCode sessions as handoffs.

use nyaaai_contract::handoff::{Cleaner, Edit, call_input, call_result};
use nyaaai_contract::json::{Object, Value, parse_json};
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryAnswer, HandoffEntryCall, HandoffEntryMessage, HandoffMade,
    HandoffRefused, HandoffSource,
};
use nyaaai_contract::text::trim_text;
use nyaaai_contract::time::iso_time;

use crate::handoff_reader::{
    HandoffOptions, made_handoff, row_of, rows_of, text_at, text_of_key, unreadable,
};

struct HeldAnswer {
    entries: Vec<HandoffEntry>,
    files: Vec<String>,
    /// Failed, cancelled or still running.
    stopped: bool,
}

/// Lines of a patch that name a file.
const PATCH_HEADS: &[&str] = &[
    "*** Add File: ",
    "*** Update File: ",
    "*** Delete File: ",
    "*** Move to: ",
];

fn place_of(messages: &[&Object], id: Option<&str>) -> Option<usize> {
    let id = id?;
    messages
        .iter()
        .position(|message| text_of_key(message, "id") == Some(id))
}

/// Only its own provider can read a native one.
fn is_summary(message: &Object) -> bool {
    text_of_key(message, "type") == Some("compaction")
        && text_of_key(message, "status") == Some("completed")
        && row_of(message.get("native"))
            .and_then(|native| native.get("messages"))
            .is_none()
}

/// What the model still saw.
fn standing<'b>(info: &Object, listed: &[&'b Object]) -> (Option<String>, Vec<&'b Object>) {
    let reverted = place_of(listed, text_at(info.get("revert"), "messageID"));
    let messages: &[&Object] = match reverted {
        Some(at) => &listed[..at],
        None => listed,
    };
    let Some(at) = messages.iter().rposition(|message| is_summary(message)) else {
        return (None, messages.to_vec());
    };
    let summary = text_of_key(messages[at], "summary").map(str::to_owned);
    let kept = place_of(messages, text_at(messages[at].get("metadata"), "keepID"));
    let from = match kept {
        Some(kept) if kept <= at => kept,
        _ => at,
    };
    (summary, messages[from..].to_vec())
}

/// A shell command the person ran is a message.
fn message_of(message: &Object, clean: Edit<'_>) -> Vec<HandoffEntry> {
    let kind = text_of_key(message, "type");
    let mut text = text_of_key(message, "text").unwrap_or("").to_owned();
    if kind == Some("shell") {
        if row_of(message.get("metadata"))
            .and_then(|metadata| metadata.get("background"))
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Vec::new();
        }
        let output = call_result(
            text_at(message.get("output"), "output").unwrap_or(""),
            clean,
        );
        let command = text_of_key(message, "command").unwrap_or("");
        text = trim_text(&format!("{command}\n{output}")).to_owned();
    }
    if trim_text(&text).is_empty() {
        return Vec::new();
    }
    let time = row_of(message.get("time"))
        .and_then(|time| time.get("created"))
        .and_then(Value::as_f64)
        .and_then(|ms| iso_time(ms as i64));
    let origin = match kind {
        Some(held) if held != "user" => Some(held.to_owned()),
        _ => None,
    };
    vec![HandoffEntry::Message(HandoffEntryMessage {
        text: clean(&text),
        time,
        origin,
    })]
}

fn edited_files(name: &str, input: Option<&Value>) -> Vec<String> {
    if name == "write" || name == "edit" {
        return text_at(input, "path")
            .map(str::to_owned)
            .into_iter()
            .collect();
    }
    if name != "patch" {
        return Vec::new();
    }
    let text = text_at(input, "patchText").unwrap_or("");
    let mut files = Vec::new();
    for line in text.split('\n') {
        for head in PATCH_HEADS {
            if let Some(rest) = line.strip_prefix(head) {
                files.push(trim_text(rest).to_owned());
            }
        }
    }
    files
}

fn call_of(part: &Object, clean: Edit<'_>) -> (HandoffEntry, Vec<String>) {
    let name = text_of_key(part, "name").unwrap_or("");
    let state = row_of(part.get("state"));
    let input = state.and_then(|state| state.get("input"));
    let entry = HandoffEntry::Call(HandoffEntryCall {
        name: clean(name),
        input: call_input(input, clean),
        result: None,
    });
    let status = state.and_then(|state| text_of_key(state, "status"));
    if status == Some("error") {
        let error = state.and_then(|state| text_at(state.get("error"), "message"));
        return (
            HandoffEntry::Call(HandoffEntryCall {
                name: clean(name),
                input: call_input(input, clean),
                result: Some(call_result(error.unwrap_or(""), clean)),
            }),
            Vec::new(),
        );
    }
    if status != Some("completed") {
        return (entry, Vec::new());
    }
    let said: Vec<&str> = state
        .map(|state| {
            rows_of(state.get("content"))
                .into_iter()
                .flat_map(|held| text_of_key(held, "text"))
                .collect()
        })
        .unwrap_or_default();
    let result = call_result(&said.join("\n"), clean);
    let files = edited_files(name, input)
        .into_iter()
        .map(|file| clean(&file))
        .collect();
    (
        HandoffEntry::Call(HandoffEntryCall {
            name: clean(name),
            input: call_input(input, clean),
            result: Some(result),
        }),
        files,
    )
}

fn answer_of(message: &Object, clean: Edit<'_>) -> HeldAnswer {
    let error = row_of(message.get("error"));
    let parts = rows_of(message.get("content"));
    // Text after the last call is written again.
    let retried = error.is_some_and(|error| text_of_key(error, "type") != Some("aborted"));
    let end = if retried {
        parts
            .iter()
            .rposition(|part| text_of_key(part, "type") == Some("tool"))
            .map_or(0, |at| at + 1)
    } else {
        parts.len()
    };
    let mut held = HeldAnswer {
        entries: Vec::new(),
        files: Vec::new(),
        stopped: error.is_some()
            || row_of(message.get("time"))
                .and_then(|time| time.get("completed"))
                .is_none(),
    };
    for part in &parts[..end] {
        let text = if text_of_key(part, "type") == Some("text") {
            text_of_key(part, "text").unwrap_or("")
        } else {
            ""
        };
        if !trim_text(text).is_empty() {
            held.entries.push(HandoffEntry::Answer(HandoffEntryAnswer {
                text: clean(text),
            }));
        }
        if text_of_key(part, "type") != Some("tool") {
            continue;
        }
        let (entry, files) = call_of(part, clean);
        held.entries.push(entry);
        held.files.extend(files);
    }
    held
}

/// Partial work of a running turn may be missing.
fn is_running(info: &Object) -> bool {
    let time = row_of(info.get("time"));
    let busy = time
        .and_then(|time| time.get("busy"))
        .and_then(Value::as_f64);
    let idle = time
        .and_then(|time| time.get("idle"))
        .and_then(Value::as_f64);
    match (busy, idle) {
        (Some(busy), Some(idle)) => idle < busy,
        (Some(_), None) => true,
        _ => false,
    }
}

/// What `opencode session export` printed, since the last compaction.
pub fn handoff_of_open_code(
    text: &str,
    options: &HandoffOptions<'_>,
) -> Result<HandoffMade, HandoffRefused> {
    let cleaner = Cleaner::new(options.secrets);
    let clean = |text: &str| cleaner.edit(text);
    let parsed = parse_json(text);
    let Some(exported) = parsed.as_ref().and_then(Value::as_object) else {
        return Err(unreadable());
    };
    let listed = exported.get("messages");
    let messages = rows_of(listed);
    let Some(listed_len) = listed.and_then(Value::as_array).map(<[Value]>::len) else {
        return Err(unreadable());
    };
    let Some(info) = exported.get("info").and_then(Value::as_object) else {
        return Err(unreadable());
    };
    if messages.len() < listed_len {
        return Err(unreadable());
    }

    let (summary, live) = standing(info, &messages);
    let mut entries: Vec<HandoffEntry> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut stopped = false;
    for message in live {
        let kind = text_of_key(message, "type");
        if matches!(kind, Some("user" | "synthetic" | "shell")) {
            entries.extend(message_of(message, &clean));
        }
        if kind != Some("assistant") {
            continue;
        }
        let held = answer_of(message, &clean);
        entries.extend(held.entries);
        for file in held.files {
            if !files.contains(&file) {
                files.push(file);
            }
        }
        stopped = held.stopped;
    }
    let last = entries.last();
    let unfinished = is_running(info)
        || stopped
        || last.is_some_and(|entry| !matches!(entry, HandoffEntry::Answer(_)));
    let from = HandoffSource {
        cli: "OpenCode".to_owned(),
        session_id: text_of_key(info, "id").map(str::to_owned),
        version: None,
        path: Some(clean(options.path)),
    };
    let handoff = Handoff {
        from,
        summary: summary.map(|held| clean(&held)),
        entries,
        files,
        left: 0,
        unfinished,
    };
    made_handoff(handoff, &clean, options.max_bytes)
}
