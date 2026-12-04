//! GitHub Copilot CLI sessions as handoffs.

use std::collections::{HashMap, HashSet};
use std::io;

use nyaaai_contract::handoff::{Cleaner, Edit, call_input, call_result};
use nyaaai_contract::json::{Object, Value, parse_json};
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryAnswer, HandoffEntryCall, HandoffEntryMessage, HandoffMade,
    HandoffRefused, HandoffSource,
};
use nyaaai_contract::text::trim_text;

use crate::handoff_reader::{
    HandoffOptions, made_handoff, rows_of, text_at, text_of_key, unreadable,
};

/// One entry of a message the model saw.
struct HeldEntry {
    entry: HandoffEntry,
    /// The call it records.
    call_id: Option<String>,
}

/// One message the model saw; a tool result has no entries.
#[derive(Default)]
struct HeldMessage {
    entries: Vec<HeldEntry>,
    files: Vec<String>,
}

/// What stood when a compaction began.
#[derive(Clone, Copy)]
struct Compaction {
    messages: usize,
    /// Last messages it keeps.
    kept: f64,
    damaged: usize,
}

struct Ended {
    summary: Option<String>,
    entries: Vec<HandoffEntry>,
    files: Vec<String>,
    unfinished: bool,
}

/// What stands since the last compaction.
struct Standing<'a> {
    clean: Edit<'a>,
    damaged: usize,
    summary: Option<String>,
    messages: Vec<HeldMessage>,
    calls: HashMap<String, HandoffEntryCall>,
    compactions: HashMap<String, Compaction>,
    running: bool,
    aborted: bool,
}

impl<'a> Standing<'a> {
    fn new(clean: Edit<'a>) -> Self {
        Self {
            clean,
            damaged: 0,
            summary: None,
            messages: Vec::new(),
            calls: HashMap::new(),
            compactions: HashMap::new(),
            running: false,
            aborted: false,
        }
    }

    fn read(&mut self, row: &Object) {
        let empty = Object::new();
        let data = row.get("data").and_then(Value::as_object).unwrap_or(&empty);
        match text_of_key(row, "type") {
            Some("user.message") => {
                let entries = self
                    .message_of(data, text_of_key(row, "timestamp"))
                    .into_iter()
                    .map(|entry| HeldEntry {
                        entry,
                        call_id: None,
                    })
                    .collect();
                self.messages.push(HeldMessage {
                    entries,
                    files: Vec::new(),
                });
            }
            Some("assistant.message") => {
                let text = text_of_key(data, "content").unwrap_or("");
                let entries = if trim_text(text).is_empty() {
                    Vec::new()
                } else {
                    vec![HeldEntry {
                        entry: HandoffEntry::Answer(HandoffEntryAnswer {
                            text: (self.clean)(text),
                        }),
                        call_id: None,
                    }]
                };
                self.messages.push(HeldMessage {
                    entries,
                    files: Vec::new(),
                });
                for call in rows_of(data.get("toolRequests")) {
                    self.call(call, text_of_key(call, "name"));
                }
            }
            Some("tool.execution_start") => {
                // A program's own calls are not the model's.
                if data.get("programToolCallId").is_none() {
                    self.call(data, text_of_key(data, "toolName"));
                }
            }
            Some("tool.execution_complete") => self.result(data),
            Some("assistant.turn_start") => {
                self.running = true;
                self.aborted = false;
            }
            Some("assistant.turn_end") => self.running = false,
            Some("abort") => self.aborted = true,
            Some("session.compaction_start") => {
                let kept = data
                    .get("retainedInputMessages")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let id = text_of_key(data, "compactionAttemptId")
                    .unwrap_or("")
                    .to_owned();
                self.compactions.insert(
                    id,
                    Compaction {
                        messages: self.messages.len(),
                        kept,
                        damaged: self.damaged,
                    },
                );
            }
            Some("session.compaction_complete") => self.compact(data),
            Some("session.context_cleared") => {
                self.summary = None;
                self.messages.clear();
                self.compactions.clear();
                self.damaged = 0;
            }
            _ => {}
        }
    }

    fn message_of(&self, data: &Object, time: Option<&str>) -> Vec<HandoffEntry> {
        let text = text_of_key(data, "content").unwrap_or("");
        let source = text_of_key(data, "source");
        // A skill's text is hidden.
        if trim_text(text).is_empty() || source.is_some_and(|held| held.starts_with("skill-")) {
            return Vec::new();
        }
        vec![HandoffEntry::Message(HandoffEntryMessage {
            text: (self.clean)(text),
            time: time.map(str::to_owned),
            origin: source.map(|held| (self.clean)(held)),
        })]
    }

    /// A call is asked for, then started.
    fn call(&mut self, row: &Object, name: Option<&str>) {
        let Some(id) = text_of_key(row, "toolCallId") else {
            return;
        };
        if self.calls.contains_key(id) {
            return;
        }
        let entry = HandoffEntryCall {
            name: (self.clean)(name.unwrap_or("")),
            input: call_input(row.get("arguments"), self.clean),
            result: None,
        };
        self.calls.insert(id.to_owned(), entry.clone());
        self.push_entry(HeldEntry {
            entry: HandoffEntry::Call(entry),
            call_id: Some(id.to_owned()),
        });
    }

    fn result(&mut self, data: &Object) {
        let id = text_of_key(data, "toolCallId").map(str::to_owned);
        let text = text_at(data.get("result"), "content")
            .or_else(|| text_at(data.get("error"), "message"))
            .unwrap_or("");
        let result = call_result(text, self.clean);
        if let Some(id) = &id
            && self.calls.contains_key(id)
        {
            if let Some(call) = self.calls.get_mut(id) {
                call.result = Some(result);
            }
            self.messages.push(HeldMessage::default());
        }
        for edit in rows_of(data.get("fileEdits")) {
            if let Some(file) = text_of_key(edit, "path") {
                let cleaned = (self.clean)(file);
                self.push_file(cleaned);
            }
        }
    }

    fn push_entry(&mut self, entry: HeldEntry) {
        if let Some(last) = self.messages.last_mut() {
            last.entries.push(entry);
            return;
        }
        self.messages.push(HeldMessage {
            entries: vec![entry],
            files: Vec::new(),
        });
    }

    fn push_file(&mut self, file: String) {
        if let Some(last) = self.messages.last_mut() {
            last.files.push(file);
            return;
        }
        self.messages.push(HeldMessage {
            entries: Vec::new(),
            files: vec![file],
        });
    }

    /// Rows after its start are live.
    fn compact(&mut self, data: &Object) {
        let Some(summary) = text_of_key(data, "summaryContent") else {
            return;
        };
        if data.get("success").and_then(Value::as_bool) != Some(true) {
            return;
        }
        let id = text_of_key(data, "compactionAttemptId")
            .unwrap_or("")
            .to_owned();
        let held = self.compactions.get(&id).copied().unwrap_or(Compaction {
            messages: self.messages.len(),
            kept: 0.0,
            damaged: self.damaged,
        });
        let cleaned = (self.clean)(summary);
        let from = ((held.messages as f64) - held.kept).max(0.0) as usize;
        let from = from.min(self.messages.len());
        self.summary = Some(cleaned);
        self.messages = self.messages.split_off(from);
        if held.kept == 0.0 {
            self.damaged = self.damaged.saturating_sub(held.damaged);
        }
        self.compactions.clear();
    }

    fn end(&self) -> Ended {
        let entries: Vec<HandoffEntry> = self
            .messages
            .iter()
            .flat_map(|message| message.entries.iter())
            .map(|held| match &held.call_id {
                Some(id) => match self.calls.get(id) {
                    Some(call) => HandoffEntry::Call(call.clone()),
                    None => held.entry.clone(),
                },
                None => held.entry.clone(),
            })
            .collect();
        let mut files: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for message in &self.messages {
            for file in &message.files {
                if seen.insert(file.clone()) {
                    files.push(file.clone());
                }
            }
        }
        let unfinished = self.running
            || self.aborted
            || entries
                .last()
                .is_some_and(|entry| !matches!(entry, HandoffEntry::Answer(_)));
        Ended {
            summary: self.summary.clone(),
            entries,
            files,
            unfinished,
        }
    }
}

/// What an `events.jsonl` holds since its last compaction.
pub fn handoff_of_copilot<I>(
    lines: I,
    options: &HandoffOptions<'_>,
) -> io::Result<Result<HandoffMade, HandoffRefused>>
where
    I: IntoIterator<Item = io::Result<String>>,
{
    let cleaner = Cleaner::new(options.secrets);
    let clean = |text: &str| cleaner.edit(text);
    let mut standing = Standing::new(&clean);
    let mut session_id: Option<String> = None;
    let mut version: Option<String> = None;

    for line in lines {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let parsed = parse_json(&line);
        let row = parsed.as_ref().and_then(Value::as_object);
        if row.is_none() {
            standing.damaged += 1;
        }
        let Some(row) = row else {
            continue;
        };
        // A sub-agent's row names it.
        if row.get("agentId").is_some() {
            continue;
        }
        if text_of_key(row, "type") == Some("session.start") {
            session_id = text_at(row.get("data"), "sessionId").map(str::to_owned);
            version = text_at(row.get("data"), "copilotVersion").map(str::to_owned);
        }
        standing.read(row);
    }

    if standing.damaged > 0 {
        return Ok(Err(unreadable()));
    }
    let ended = standing.end();
    let from = HandoffSource {
        cli: "GitHub Copilot CLI".to_owned(),
        session_id,
        version,
        path: Some(clean(options.path)),
    };
    let handoff = Handoff {
        from,
        summary: ended.summary,
        entries: ended.entries,
        files: ended.files,
        left: 0,
        unfinished: ended.unfinished,
    };
    Ok(made_handoff(handoff, &clean, options.max_bytes))
}
