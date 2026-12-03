//! What every handoff reader shares.

use nyaaai_contract::json::{Object, Value, parse_json, stringify_json};
use nyaaai_contract::secret::{Spelling, scrub_spellings, secret_spellings};
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryCall, HandoffMade, HandoffRefusal, HandoffRefused,
};

use crate::handoff::{
    CALLS_END, CALLS_START, GAP, HANDOFF_MAX_BYTES, OPENING_END, OPENING_START, capped_handoff,
    paragraphs, short_input, short_result,
};
use crate::prompts;

/// Cleans one text.
pub type Edit<'a> = &'a dyn Fn(&str) -> String;

/// What a reader is given.
pub struct HandoffOptions<'a> {
    /// Where the original can be read.
    pub path: &'a str,
    /// Known secrets; scrubbed from every text.
    pub secrets: &'a [String],
    /// `HANDOFF_MAX_BYTES` when absent.
    pub max_bytes: Option<usize>,
}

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

pub fn row_of(value: Option<&Value>) -> Option<&Object> {
    value.and_then(Value::as_object)
}

pub fn rows_of(value: Option<&Value>) -> Vec<&Object> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_object).collect(),
        _ => Vec::new(),
    }
}

pub fn text_at<'a>(row: Option<&'a Value>, key: &str) -> Option<&'a str> {
    row.and_then(|held| held.get(key)).and_then(Value::as_str)
}

pub fn text_of_key<'a>(row: &'a Object, key: &str) -> Option<&'a str> {
    row.get(key).and_then(Value::as_str)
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

/// A record of calls becomes the calls again.
fn unrecorded(entry: HandoffEntry, clean: Edit<'_>) -> Vec<HandoffEntry> {
    let text = match &entry {
        HandoffEntry::Message(held) => &held.text,
        _ => return vec![entry],
    };
    let Some(inner) = text
        .strip_prefix(CALLS_START)
        .and_then(|rest| rest.strip_suffix(CALLS_END))
    else {
        return vec![entry];
    };
    let lines: Vec<&str> = inner.split('\n').skip(1).collect();
    let mut calls: Vec<HandoffEntry> = Vec::new();
    for line in &lines {
        let parsed = parse_json(line);
        let row = parsed.as_ref();
        let (Some(name), Some(input)) = (text_at(row, "name"), text_at(row, "input")) else {
            continue;
        };
        let result = text_at(row, "result");
        calls.push(HandoffEntry::Call(HandoffEntryCall {
            name: clean(name),
            input: short_input(&clean(input)),
            result: result.map(|held| call_result(held, clean)),
        }));
    }
    if !calls.is_empty() && calls.len() == lines.len() {
        calls
    } else {
        vec![entry]
    }
}

/// Absent when no opening starts the text.
fn after_opening(text: &str) -> Option<String> {
    let body = text.strip_prefix(OPENING_START)?;
    let at = body.find(OPENING_END)?;
    let rest = &body[at + OPENING_END.len()..];
    Some(rest.strip_prefix(GAP).unwrap_or(rest).to_owned())
}

/// A writer's last words, off the last answer.
fn without_stop(mut entries: Vec<HandoffEntry>) -> (Vec<HandoffEntry>, bool) {
    let Some(HandoffEntry::Answer(last)) = entries.last() else {
        return (entries, false);
    };
    if last.text == prompts::HANDOFF_UNFINISHED {
        entries.pop();
        return (entries, true);
    }
    let end = format!("{GAP}{}", prompts::HANDOFF_UNFINISHED);
    if !last.text.ends_with(&end) {
        return (entries, false);
    }
    if let Some(HandoffEntry::Answer(held)) = entries.last_mut() {
        let keep = held.text.len().saturating_sub(end.len());
        held.text.truncate(keep);
    }
    (entries, true)
}

/// Takes a writer's own words out; the rest is the summary.
fn unseeded(handoff: Handoff) -> Handoff {
    let first = handoff.entries.first();
    let summed = handoff
        .summary
        .as_ref()
        .and_then(|text| after_opening(text));
    let asked = match (&summed, first) {
        (None, Some(HandoffEntry::Message(held))) => after_opening(&held.text),
        _ => None,
    };
    if summed.is_none() && asked.is_none() {
        return handoff;
    }

    let mut texts: Vec<String> = Vec::new();
    match &summed {
        Some(text) => {
            if !text.is_empty() {
                texts.push(text.clone());
            }
        }
        None => {
            if let Some(text) = &handoff.summary
                && !text.is_empty()
            {
                texts.push(text.clone());
            }
            if let Some(text) = &asked
                && !text.is_empty()
            {
                texts.push(text.clone());
            }
        }
    }
    let talk: Vec<HandoffEntry> = if summed.is_none() {
        handoff.entries.iter().skip(1).cloned().collect()
    } else {
        handoff.entries.clone()
    };
    let (said, changed) = without_stop(talk);
    let ready = matches!(
        said.first(),
        Some(HandoffEntry::Answer(held)) if held.text == prompts::HANDOFF_READY
    );
    let entries = if ready {
        said.into_iter().skip(1).collect()
    } else {
        said
    };
    Handoff {
        from: handoff.from,
        summary: if texts.is_empty() {
            None
        } else {
            Some(paragraphs(&texts))
        },
        entries,
        files: handoff.files,
        left: handoff.left,
        unfinished: handoff.unfinished || changed,
    }
}

pub fn unreadable() -> HandoffRefused {
    HandoffRefused {
        reason: HandoffRefusal::UnreadableRows,
        detail: "The session file has a damaged row.".to_owned(),
    }
}

pub fn no_conversation() -> HandoffRefused {
    HandoffRefused {
        reason: HandoffRefusal::NoConversation,
        detail: "The session file holds no conversation.".to_owned(),
    }
}

pub fn made_handoff(
    held: Handoff,
    clean: Edit<'_>,
    max_bytes: Option<usize>,
) -> Result<HandoffMade, HandoffRefused> {
    let entries = held
        .entries
        .into_iter()
        .flat_map(|entry| unrecorded(entry, clean))
        .collect();
    let handoff = unseeded(Handoff {
        entries,
        left: 0,
        ..held
    });
    if handoff.summary.is_none() && handoff.entries.is_empty() {
        return Err(no_conversation());
    }
    Ok(HandoffMade {
        handoff: capped_handoff(handoff, max_bytes.unwrap_or(HANDOFF_MAX_BYTES)),
    })
}
