//! Codex threads as handoffs.

use nyaaai_contract::handoff::whole_input;
use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryAnswer, HandoffEntryCall, HandoffEntryMessage, HandoffMade,
    HandoffRefused, HandoffSource,
};
use nyaaai_contract::text::trim_text;
use nyaaai_contract::time::iso_time;

use crate::codex::rollout::{CodexMessage, CodexRole, CodexRollout, codex_injected};
use crate::handoff_reader::{
    HandoffOptions, made_handoff, row_of, rows_of, text_at, text_of_key, unreadable,
};

const SECOND_MS: f64 = 1000.0;

/// The text parts of one type, a line each.
fn texts_of(parts: Option<&Value>, kind: &str) -> String {
    rows_of(parts)
        .into_iter()
        .filter(|part| text_of_key(part, "type") == Some(kind))
        .map(|part| text_of_key(part, "text").unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

/// One in progress never finished; any other end but `completed` failed.
fn call_of(item: &Object) -> Option<HandoffEntry> {
    let status = text_of_key(item, "status");
    let made = |name: &str, input: Option<&Value>, result: &str| {
        HandoffEntry::Call(HandoffEntryCall {
            name: name.to_owned(),
            input: whole_input(input),
            result: if status == Some("inProgress") {
                None
            } else {
                Some(result.to_owned())
            },
            failed: if status == Some("completed") || status == Some("inProgress") {
                None
            } else {
                Some(())
            },
        })
    };
    match text_of_key(item, "type") {
        Some("commandExecution") => {
            let command = text_of_key(item, "command").unwrap_or("");
            let cwd = text_of_key(item, "cwd");
            let mut input = Object::new();
            input.insert("command", Value::from(command));
            if let Some(cwd) = cwd {
                input.insert("cwd", Value::from(cwd));
            }
            Some(made(
                "shell",
                Some(&Value::Object(input)),
                text_of_key(item, "aggregatedOutput").unwrap_or(""),
            ))
        }
        Some("fileChange") => {
            let changes = rows_of(item.get("changes"))
                .into_iter()
                .map(|change| Value::Object(change.clone()))
                .collect();
            let mut input = Object::new();
            input.insert("changes", Value::Array(changes));
            Some(made("apply_patch", Some(&Value::Object(input)), ""))
        }
        Some("mcpToolCall") => {
            let said = text_at(item.get("error"), "message")
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    texts_of(
                        row_of(item.get("result")).and_then(|result| result.get("content")),
                        "text",
                    )
                });
            let name = format!(
                "{}.{}",
                text_of_key(item, "server").unwrap_or(""),
                text_of_key(item, "tool").unwrap_or("")
            );
            Some(made(&name, item.get("arguments"), &said))
        }
        Some("dynamicToolCall") => Some(made(
            text_of_key(item, "tool").unwrap_or(""),
            item.get("arguments"),
            &texts_of(item.get("contentItems"), "inputText"),
        )),
        _ => None,
    }
}

fn push_injected(entries: &mut Vec<HandoffEntry>, injected: &mut Vec<CodexMessage>, line: i64) {
    while injected.first().is_some_and(|message| message.at < line) {
        let message = injected.remove(0);
        if trim_text(&message.text).is_empty() {
            continue;
        }
        entries.push(match message.role {
            CodexRole::User => HandoffEntry::Message(HandoffEntryMessage {
                text: message.text,
                time: None,
                origin: None,
            }),
            CodexRole::Assistant => HandoffEntry::Answer(HandoffEntryAnswer { text: message.text }),
        });
    }
}

/// What a thread's turns hold, oldest first, with the injected messages of its rollout where they stand.
/// Its own compaction's summary is sealed, so the turns before one stay.
/// Reasoning, plans and its other items are left out.
pub fn handoff_of_codex(
    thread: Option<&Value>,
    turns: &[Value],
    rollout: CodexRollout,
    options: &HandoffOptions<'_>,
) -> Result<HandoffMade, HandoffRefused> {
    let mut entries: Vec<HandoffEntry> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let ids: Vec<String> = turns
        .iter()
        .filter_map(|turn| text_at(Some(turn), "id").map(str::to_owned))
        .collect();
    let mut injected = codex_injected(&rollout, &ids);
    let mut ended: Option<String> = Some("completed".to_owned());
    for held in turns {
        let Some(turn) = row_of(Some(held)) else {
            return Err(unreadable());
        };
        if turn.get("items").and_then(Value::as_array).is_none() {
            return Err(unreadable());
        }
        // A turn the rollout does not place follows them all.
        let line = text_of_key(turn, "id")
            .and_then(|id| rollout.turns.get(id).copied())
            .unwrap_or(i64::MAX);
        push_injected(&mut entries, &mut injected, line);
        ended = text_of_key(turn, "status").map(str::to_owned);
        let started = turn.get("startedAt").and_then(Value::as_f64);
        let time = started.and_then(|started| {
            let ms = started * SECOND_MS;
            if ms.fract() != 0.0 || ms < i64::MIN as f64 || ms > i64::MAX as f64 {
                None
            } else {
                iso_time(ms as i64)
            }
        });
        for item in rows_of(turn.get("items")) {
            if text_of_key(item, "type") == Some("userMessage") {
                let text = texts_of(item.get("content"), "text");
                if !trim_text(&text).is_empty() {
                    entries.push(HandoffEntry::Message(HandoffEntryMessage {
                        text,
                        time: time.clone(),
                        origin: None,
                    }));
                }
            }
            if text_of_key(item, "type") == Some("agentMessage") {
                let text = text_of_key(item, "text").unwrap_or("").to_owned();
                if !trim_text(&text).is_empty() {
                    entries.push(HandoffEntry::Answer(HandoffEntryAnswer { text }));
                }
            }
            let Some(call) = call_of(item) else {
                continue;
            };
            entries.push(call);
            if text_of_key(item, "type") != Some("fileChange")
                || text_of_key(item, "status") != Some("completed")
            {
                continue;
            }
            for change in rows_of(item.get("changes")) {
                if let Some(file) = text_of_key(change, "path") {
                    files.push(file.to_owned());
                }
            }
        }
    }
    push_injected(&mut entries, &mut injected, i64::MAX);
    let session_id = text_at(thread, "id").map(str::to_owned);
    let version = text_at(thread, "cliVersion").map(str::to_owned);
    let from = HandoffSource {
        cli: "Codex".to_owned(),
        session_id,
        version,
        path: Some(options.path.to_owned()),
    };
    let last = entries.last();
    let unfinished = ended.as_deref() != Some("completed")
        || last.is_some_and(|entry| !matches!(entry, HandoffEntry::Answer(_)));
    let mut kept: Vec<String> = Vec::new();
    for file in files {
        if !kept.contains(&file) {
            kept.push(file);
        }
    }
    made_handoff(
        Handoff {
            from,
            summary: None,
            entries,
            files: kept,
            left: 0,
            unfinished,
        },
        options.max_bytes,
    )
}
