//! Conversation handoffs, from any backend.

use crate::json::{Object, Value, parse_json, stringify_json};
use crate::number::number_text;
pub use crate::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryCall, HandoffMade, HandoffRefusal, HandoffRefused,
    HandoffSource,
};
use crate::text::utf8_length;

use crate::prompts;

/// Messages in a row, then what followed.
struct HandoffTurn {
    asked: Vec<String>,
    replied: Vec<String>,
}

/// Who says a seeded turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedKind {
    Opening,
    Message,
    Answer,
}

/// A past tool call, as a CLI's own session holds one.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedCall {
    pub name: String,
    pub input: Object,
    /// `HANDOFF_OPEN_RESULT` when it never finished.
    pub result: String,
    /// Failed, or never finished.
    pub failed: bool,
    /// It never finished.
    pub open: bool,
}

/// An answer is the assistant's, with its calls; the rest is the user's.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedTurn {
    pub kind: SeedKind,
    pub text: String,
    /// Empty unless an answer.
    pub calls: Vec<SeedCall>,
}

/// Cleans one text.
pub type Edit<'a> = &'a dyn Fn(&str) -> String;

pub const HANDOFF_MAX_BYTES: usize = 400_000;

pub const GAP: &str = "\n\n";
/// Tags no person types.
pub const OPENING_START: &str = "<nyaaai-handoff>\n";
pub const OPENING_END: &str = "\n</nyaaai-handoff>";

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

/// Empties oldest results, then inputs, then drops entries; the last message stays.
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

/// An input that is no object is held under `input`.
fn seed_input(input: &str) -> Object {
    if input.is_empty() {
        return Object::new();
    }
    if let Some(Value::Object(held)) = parse_json(input) {
        return held;
    }
    let mut held = Object::new();
    held.insert("input", Value::from(input));
    held
}

fn answer_turn(text: String) -> SeedTurn {
    SeedTurn {
        kind: SeedKind::Answer,
        text,
        calls: Vec::new(),
    }
}

/// Joins an answer onto a callless answer above it.
fn push_answer(turns: &mut Vec<SeedTurn>, text: String) {
    if let Some(last) = turns.last_mut()
        && last.kind == SeedKind::Answer
        && last.calls.is_empty()
    {
        last.text = paragraphs(&[std::mem::take(&mut last.text), text]);
        return;
    }
    turns.push(answer_turn(text));
}

/// Opening first, each call with its answer; it ends on an answer.
pub fn seed_turns(handoff: &Handoff) -> Vec<SeedTurn> {
    let mut turns = vec![SeedTurn {
        kind: SeedKind::Opening,
        text: opening_text(handoff),
        calls: Vec::new(),
    }];

    if !matches!(handoff.entries.first(), Some(HandoffEntry::Answer(_))) {
        push_answer(&mut turns, prompts::HANDOFF_READY.to_owned());
    }
    for entry in &handoff.entries {
        let call = match entry {
            HandoffEntry::Answer(held) => {
                push_answer(&mut turns, held.text.clone());
                continue;
            }
            HandoffEntry::Message(_) => {
                turns.push(SeedTurn {
                    kind: SeedKind::Message,
                    text: entry_text(entry),
                    calls: Vec::new(),
                });
                continue;
            }
            HandoffEntry::Call(call) => call,
        };
        if turns.last().map(|turn| turn.kind) != Some(SeedKind::Answer) {
            turns.push(answer_turn(String::new()));
        }
        let open = call.result.is_none();
        let made = SeedCall {
            name: call.name.clone(),
            input: seed_input(&call.input),
            result: call
                .result
                .clone()
                .unwrap_or_else(|| prompts::HANDOFF_OPEN_RESULT.to_owned()),
            failed: open || call.failed.is_some(),
            open,
        };
        if let Some(last) = turns.last_mut() {
            last.calls.push(made);
        }
    }
    let ends_on_answer = turns.last().map(|turn| turn.kind) == Some(SeedKind::Answer);
    if handoff.unfinished || !ends_on_answer {
        push_answer(&mut turns, prompts::HANDOFF_UNFINISHED.to_owned());
    }
    turns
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

/// A call's input as JSON text.
pub fn whole_input(input: Option<&Value>) -> String {
    match input {
        Some(Value::String(text)) => text.clone(),
        None | Some(Value::Null) => stringify_json(&Value::Object(Object::new())),
        Some(held) => stringify_json(held),
    }
}

/// A past call as text, for a CLI whose session takes no call records.
pub fn seed_call_text(call: &SeedCall) -> String {
    let named = if call.input.is_empty() {
        call.name.clone()
    } else {
        format!(
            "{} {}",
            call.name,
            stringify_json(&Value::Object(call.input.clone()))
        )
    };
    if call.open {
        return prompts::handoff_open_call(&named);
    }
    if call.result.is_empty() {
        prompts::handoff_call(&named)
    } else {
        format!(
            "{}\n{}",
            prompts::handoff_call(&named),
            fenced(&call.result)
        )
    }
}
