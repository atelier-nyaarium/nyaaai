//! Conversation handoffs, from any backend.

use crate::json::{Object, Value, stringify_json};
use crate::number::number_text;
use crate::secret::{Spelling, scrub_spellings, secret_spellings};
pub use crate::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryCall, HandoffMade, HandoffRefusal, HandoffRefused,
    HandoffSource,
};
use crate::text::{cut_utf8, utf8_length};

use crate::prompts;

/// Messages in a row, then what followed.
struct HandoffTurn {
    asked: Vec<String>,
    replied: Vec<String>,
}

/// Who says a seeded message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKind {
    Opening,
    Message,
    Answer,
    Calls,
}

/// One message of a seeded session.
pub struct SeedMessage {
    pub kind: SeedKind,
    pub text: String,
}

/// Cleans one text.
pub type Edit<'a> = &'a dyn Fn(&str) -> String;

/// Scrubs the secret spellings it was made from.
pub struct Cleaner {
    spellings: Vec<Spelling>,
}

impl Cleaner {
    pub fn new(secrets: &[String]) -> Self {
        Self {
            spellings: secrets
                .iter()
                .flat_map(|secret| secret_spellings(secret))
                .collect(),
        }
    }

    pub fn edit(&self, text: &str) -> String {
        if self.spellings.is_empty() {
            text.to_owned()
        } else {
            scrub_spellings(text, &self.spellings)
        }
    }
}

pub const HANDOFF_MAX_BYTES: usize = 400_000;
const INPUT_BYTES: usize = 500;
const RESULT_BYTES: usize = 2000;

pub const GAP: &str = "\n\n";
/// Tags no person types.
pub const OPENING_START: &str = "<nyaaai-handoff>\n";
pub const OPENING_END: &str = "\n</nyaaai-handoff>";
pub const CALLS_START: &str = "<nyaaai-calls>\n";
pub const CALLS_END: &str = "\n</nyaaai-calls>";

fn short(text: &str, max_bytes: usize) -> String {
    cut_utf8(text, max_bytes).to_owned()
}

pub fn short_input(text: &str) -> String {
    short(text, INPUT_BYTES)
}

pub fn short_result(text: &str) -> String {
    short(text, RESULT_BYTES)
}

fn text_bytes(entry: &HandoffEntry) -> usize {
    match entry {
        HandoffEntry::Call(call) => {
            utf8_length(&call.name)
                + utf8_length(&call.input)
                + utf8_length(call.result.as_deref().unwrap_or(""))
        }
        HandoffEntry::Message(held) => utf8_length(&held.text),
        HandoffEntry::Answer(held) => utf8_length(&held.text),
    }
}

/// Shortens inputs and results; the last message stays.
pub fn capped_handoff(handoff: Handoff, max_bytes: usize) -> Handoff {
    let mut entries = handoff.entries.clone();
    let last = entries
        .iter()
        .rposition(|entry| matches!(entry, HandoffEntry::Message(_)));
    let free = last.unwrap_or(entries.len());
    let mut bytes = entries.iter().map(text_bytes).sum::<usize>()
        + handoff.summary.as_deref().map(utf8_length).unwrap_or(0);

    for entry in &mut entries[..free] {
        if bytes <= max_bytes {
            break;
        }
        if let HandoffEntry::Call(call) = entry
            && let Some(result) = &mut call.result
        {
            bytes -= utf8_length(result);
            *result = String::new();
        }
    }
    for entry in &mut entries[..free] {
        if bytes <= max_bytes {
            break;
        }
        if let HandoffEntry::Call(call) = entry {
            bytes -= utf8_length(&call.input);
            call.input = String::new();
        }
    }
    let mut left = 0usize;
    for entry in &entries[..free] {
        if bytes <= max_bytes {
            break;
        }
        bytes -= text_bytes(entry);
        left += 1;
    }
    let kept = entries.split_off(left);
    Handoff {
        entries: kept,
        left: handoff.left + left as u64,
        ..handoff
    }
}

/// Its text cannot close the fence.
fn fenced(text: &str) -> String {
    let mut longest = 2usize;
    let mut run = 0usize;
    for char in text.chars() {
        run = if char == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    format!("{fence}\n{text}\n{fence}")
}

fn entry_text(entry: &HandoffEntry) -> String {
    match entry {
        HandoffEntry::Answer(held) => held.text.clone(),
        HandoffEntry::Message(held) => match &held.origin {
            None => held.text.clone(),
            Some(origin) => prompts::handoff_origin(origin, &fenced(&held.text)),
        },
        HandoffEntry::Call(call) => {
            let named = if call.input.is_empty() {
                call.name.clone()
            } else {
                format!("{} {}", call.name, call.input)
            };
            match &call.result {
                None => prompts::handoff_open_call(&named),
                Some(result) if result.is_empty() => prompts::handoff_call(&named),
                Some(result) => {
                    format!("{}\n{}", prompts::handoff_call(&named), fenced(result))
                }
            }
        }
    }
}

/// The first turn may hold no message.
fn handoff_turns(entries: &[HandoffEntry]) -> Vec<HandoffTurn> {
    let mut turns = vec![HandoffTurn {
        asked: Vec::new(),
        replied: Vec::new(),
    }];
    for entry in entries {
        let message = matches!(entry, HandoffEntry::Message(_));
        if message && turns.last().is_some_and(|turn| !turn.replied.is_empty()) {
            turns.push(HandoffTurn {
                asked: Vec::new(),
                replied: Vec::new(),
            });
        }
        let text = entry_text(entry);
        if let Some(turn) = turns.last_mut() {
            if message {
                turn.asked.push(text);
            } else {
                turn.replied.push(text);
            }
        }
    }
    turns
}

pub fn paragraphs(texts: &[String]) -> String {
    texts.join(GAP)
}

/// Each turn under its headings.
pub fn turn_texts(entries: &[HandoffEntry]) -> Vec<String> {
    handoff_turns(entries)
        .into_iter()
        .flat_map(|turn| {
            let mut texts: Vec<String> = Vec::new();
            if !turn.asked.is_empty() {
                texts.push(prompts::handoff_user(&paragraphs(&turn.asked)));
            }
            if !turn.replied.is_empty() {
                texts.push(prompts::handoff_assistant(&paragraphs(&turn.replied)));
            }
            texts
        })
        .collect()
}

/// Changed files and dropped entries.
pub fn handoff_notes(handoff: &Handoff) -> Vec<String> {
    let mut notes = Vec::new();
    if !handoff.files.is_empty() {
        let files = handoff
            .files
            .iter()
            .map(|file| format!("- {file}"))
            .collect::<Vec<String>>()
            .join("\n");
        notes.push(prompts::handoff_files(&files));
    }
    if handoff.left > 0 {
        notes.push(prompts::handoff_left(&number_text(handoff.left as f64)));
    }
    notes
}

/// No line of it can be a tag.
fn one_line(text: &str) -> String {
    text.replace('\r', "\\r").replace('\n', "\\n")
}

fn frame_text(handoff: &Handoff) -> String {
    prompts::handoff_frame(&one_line(&handoff.from.cli))
}

/// None when no file holds the transcript.
fn source_text(handoff: &Handoff) -> Option<String> {
    let path = handoff.from.path.as_deref()?;
    Some(prompts::handoff_source(&one_line(path)))
}

pub fn seed_title(handoff: &Handoff) -> String {
    prompts::handoff_title(&one_line(&handoff.from.cli))
}

/// The marked block, then what a later move keeps.
fn opening_text(handoff: &Handoff) -> String {
    let frame = frame_text(handoff);
    let mut parts = vec![format!("{OPENING_START}{frame}{OPENING_END}")];
    if let Some(summary) = &handoff.summary {
        parts.push(summary.clone());
    }
    parts.extend(handoff_notes(handoff));
    parts.extend(source_text(handoff));
    paragraphs(&parts)
}

/// No result can close the tag.
fn call_line(call: &HandoffEntryCall) -> String {
    let mut object = Object::new();
    object.insert("name", Value::from(call.name.as_str()));
    object.insert("input", Value::from(call.input.as_str()));
    if let Some(result) = &call.result {
        object.insert("result", Value::from(result.as_str()));
    }
    stringify_json(&Value::Object(object)).replace('<', "\\u003c")
}

/// Calls that already ran, as one marked message in the user's role.
fn calls_record(calls: &[HandoffEntryCall]) -> String {
    let mut lines = vec![prompts::HANDOFF_CALLS.to_owned()];
    lines.extend(calls.iter().map(call_line));
    format!("{CALLS_START}{}{CALLS_END}", lines.join("\n"))
}

/// Joins an answer onto the one above it.
fn push_answer(messages: &mut Vec<SeedMessage>, text: String) {
    if let Some(SeedMessage {
        kind: SeedKind::Answer,
        text: last,
    }) = messages.last_mut()
    {
        *last = paragraphs(&[last.clone(), text]);
        return;
    }
    messages.push(SeedMessage {
        kind: SeedKind::Answer,
        text,
    });
}

/// Writes the calls held so far as one record.
fn record_calls(messages: &mut Vec<SeedMessage>, calls: &mut Vec<HandoffEntryCall>) {
    if calls.is_empty() {
        return;
    }
    messages.push(SeedMessage {
        kind: SeedKind::Calls,
        text: calls_record(calls),
    });
    calls.clear();
}

/// What a seeded session says, opening first; it ends on an answer.
pub fn seed_messages(handoff: &Handoff) -> Vec<SeedMessage> {
    let mut messages = vec![SeedMessage {
        kind: SeedKind::Opening,
        text: opening_text(handoff),
    }];
    let mut calls: Vec<HandoffEntryCall> = Vec::new();

    if !matches!(handoff.entries.first(), Some(HandoffEntry::Answer(_))) {
        push_answer(&mut messages, prompts::HANDOFF_READY.to_owned());
    }
    for entry in &handoff.entries {
        match entry {
            HandoffEntry::Call(call) => calls.push(call.clone()),
            HandoffEntry::Answer(held) => {
                record_calls(&mut messages, &mut calls);
                push_answer(&mut messages, held.text.clone());
            }
            HandoffEntry::Message(_) => {
                record_calls(&mut messages, &mut calls);
                messages.push(SeedMessage {
                    kind: SeedKind::Message,
                    text: entry_text(entry),
                });
            }
        }
    }
    record_calls(&mut messages, &mut calls);
    let ends_on_answer = matches!(
        messages.last(),
        Some(SeedMessage {
            kind: SeedKind::Answer,
            ..
        })
    );
    if handoff.unfinished || !ends_on_answer {
        push_answer(&mut messages, prompts::HANDOFF_UNFINISHED.to_owned());
    }
    messages
}

/// Markdown for a CLI that takes no seed.
pub fn handoff_text(handoff: &Handoff) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(frame_text(handoff));
    if let Some(summary) = &handoff.summary {
        parts.push(prompts::handoff_summary(summary));
    }
    parts.extend(turn_texts(&handoff.entries));
    parts.push(prompts::HANDOFF_END.to_owned());
    parts.extend(handoff_notes(handoff));
    parts.push(if handoff.unfinished {
        prompts::HANDOFF_UNFINISHED.to_owned()
    } else {
        prompts::HANDOFF_FINISHED.to_owned()
    });
    parts.extend(source_text(handoff));
    paragraphs(&parts)
}

/// Edits every text and key.
fn edited(value: &Value, edit: Edit<'_>) -> Value {
    match value {
        Value::String(text) => Value::String(edit(text)),
        Value::Array(items) => Value::Array(items.iter().map(|item| edited(item, edit)).collect()),
        Value::Object(object) => {
            let mut out = Object::new();
            for (key, item) in object.iter() {
                out.insert(edit(key), edited(item, edit));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

pub fn whole_input(input: Option<&Value>, clean: Edit<'_>) -> String {
    if let Some(Value::String(text)) = input {
        return clean(text);
    }
    let value = match input {
        None | Some(Value::Null) => Value::Object(Object::new()),
        Some(held) => edited(held, clean),
    };
    stringify_json(&value)
}

pub fn call_input(input: Option<&Value>, clean: Edit<'_>) -> String {
    short_input(&whole_input(input, clean))
}

pub fn call_result(text: &str, clean: Edit<'_>) -> String {
    short_result(&clean(text))
}

pub fn is_call_record(text: &str) -> bool {
    text.starts_with(CALLS_START) && text.ends_with(CALLS_END)
}
