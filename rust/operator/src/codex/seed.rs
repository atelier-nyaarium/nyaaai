//! What a new Codex thread is given.

use nyaaai_contract::handoff::{
    SeedKind, SeedTurn, paragraphs, seed_call_text, seed_title, seed_turns,
};
use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::shapes::handoff::Handoff;

use crate::prompts::summary_stands;

pub struct CodexSeed {
    /// The thread's name.
    pub name: String,
    /// Appended to what its model sees.
    pub items: Vec<Value>,
}

struct Said {
    role: &'static str,
    text: String,
}

/// Versions the seed is proven on.
pub const CODEX_SEED_VERSIONS: &[&str] = &["0.164.0"];

/// Messages only: a past call is text in the answer that made it, and answers in a row are one message,
/// so a seed read back and written again is the same seed.
pub fn codex_items(turns: &[SeedTurn]) -> Vec<Value> {
    let mut said: Vec<Said> = Vec::new();
    for turn in turns {
        if turn.kind != SeedKind::Answer {
            said.push(Said {
                role: "user",
                text: turn.text.clone(),
            });
            continue;
        }
        let mut texts: Vec<String> = Vec::new();
        if !turn.text.is_empty() {
            texts.push(turn.text.clone());
        }
        texts.extend(turn.calls.iter().map(seed_call_text));
        let text = paragraphs(&texts);
        if let Some(last) = said.last_mut()
            && last.role == "assistant"
        {
            last.text = paragraphs(&[last.text.clone(), text]);
        } else {
            said.push(Said {
                role: "assistant",
                text,
            });
        }
    }
    said.into_iter()
        .map(|held| {
            let mut part = Object::new();
            part.insert(
                "type",
                Value::from(if held.role == "user" {
                    "input_text"
                } else {
                    "output_text"
                }),
            );
            part.insert("text", Value::from(held.text));
            let mut message = Object::new();
            message.insert("type", Value::from("message"));
            message.insert("role", Value::from(held.role));
            message.insert("content", Value::Array(vec![Value::Object(part)]));
            Value::Object(message)
        })
        .collect()
}

/// Ends on an answer.
pub fn codex_seed(handoff: &Handoff) -> CodexSeed {
    CodexSeed {
        name: seed_title(handoff),
        items: codex_items(&seed_turns(handoff)),
    }
}

/// What a thread compacted from another is given: the summary where a seed opens, then the turns kept.
pub fn codex_compacted(kept: &Handoff, summary: &str) -> Vec<Value> {
    let mut turns = seed_turns(kept);
    if !turns.is_empty() {
        turns.remove(0);
    }
    let mut all = vec![SeedTurn {
        kind: SeedKind::Opening,
        text: summary_stands(summary),
        calls: Vec::new(),
    }];
    all.extend(turns);
    codex_items(&all)
}
