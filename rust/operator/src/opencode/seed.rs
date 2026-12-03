//! OpenCode session import files.

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::time::Clock;

use crate::handoff::{HandoffTurn, handoff_notes, handoff_turns, paragraphs};
use crate::prompts;

pub struct OpenCodeModel {
    pub provider_id: String,
    pub id: String,
}

pub struct OpenCodeSeedOptions<'a> {
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
    /// The new session's folder.
    pub folder: &'a str,
    /// Absent leaves OpenCode's own choice.
    pub model: Option<&'a OpenCodeModel>,
    /// `build` when absent.
    pub agent: Option<&'a str>,
}

/// Versions the import is proven on.
pub const OPENCODE_SEED_VERSIONS: &[&str] = &["2.4.3"];

/// An answer must name a model.
const NO_PROVIDER: &str = "handoff";
const NO_MODEL: &str = "handoff";

fn model_json(model: &OpenCodeModel) -> Value {
    let mut object = Object::new();
    object.insert("providerID", Value::from(model.provider_id.as_str()));
    object.insert("id", Value::from(model.id.as_str()));
    Value::Object(object)
}

fn default_model() -> Value {
    let mut object = Object::new();
    object.insert("providerID", Value::from(NO_PROVIDER));
    object.insert("id", Value::from(NO_MODEL));
    Value::Object(object)
}

fn user_message(id: &str, text: &str, now: i64) -> Value {
    let mut time = Object::new();
    time.insert("created", Value::Number(now as f64));
    let mut object = Object::new();
    object.insert("id", Value::from(id));
    object.insert("type", Value::from("user"));
    object.insert("text", Value::from(text));
    object.insert("time", Value::Object(time));
    Value::Object(object)
}

fn assistant_message(
    id: &str,
    text: &str,
    agent: &str,
    model: Option<&OpenCodeModel>,
    now: i64,
) -> Value {
    let mut time = Object::new();
    time.insert("created", Value::Number(now as f64));
    time.insert("completed", Value::Number(now as f64));
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    let mut object = Object::new();
    object.insert("id", Value::from(id));
    object.insert("type", Value::from("assistant"));
    object.insert("agent", Value::from(agent));
    object.insert("model", model.map_or_else(default_model, model_json));
    object.insert("content", Value::Array(vec![Value::Object(part)]));
    object.insert("time", Value::Object(time));
    Value::Object(object)
}

/// Text for `opencode session import`; ends on an answer.
pub fn open_code_seed(handoff: &Handoff, options: &OpenCodeSeedOptions<'_>) -> String {
    let now = options.clock.now_ms();
    let agent = options.agent.unwrap_or("build");
    let mut opening: Vec<String> = vec![prompts::handoff_frame(&handoff.from.cli)];
    opening.extend(handoff_notes(handoff));
    opening.push(prompts::handoff_source(&handoff.from.path));
    if let Some(summary) = &handoff.summary {
        opening.push(prompts::handoff_summary(summary));
    }

    let mut held = handoff_turns(&handoff.entries);
    // A turn is always present.
    let first = held.remove(0);
    let mut turns: Vec<HandoffTurn> = Vec::new();
    if first.asked.is_empty() {
        let mut replied = vec![prompts::HANDOFF_READY.to_owned()];
        replied.extend(first.replied);
        turns.push(HandoffTurn {
            asked: opening,
            replied,
        });
        turns.extend(held);
    } else {
        turns.push(HandoffTurn {
            asked: opening,
            replied: vec![prompts::HANDOFF_READY.to_owned()],
        });
        turns.push(first);
        turns.extend(held);
    }
    let session_id = format!("ses_{}", options.ids.new_id());
    let last_at = turns.len().saturating_sub(1);
    let mut messages: Vec<Value> = Vec::new();
    for (at, turn) in turns.into_iter().enumerate() {
        let stopped = at == last_at && (handoff.unfinished || turn.replied.is_empty());
        let mut said = turn.replied;
        if stopped {
            said.push(prompts::HANDOFF_UNFINISHED.to_owned());
        }
        let replied = paragraphs(&said);
        let asked = paragraphs(&turn.asked);
        let user_id = format!("msg_{}", options.ids.new_id());
        let assistant_id = format!("msg_{}", options.ids.new_id());
        messages.push(user_message(&user_id, &asked, now));
        messages.push(assistant_message(
            &assistant_id,
            &replied,
            agent,
            options.model,
            now,
        ));
    }

    let mut cache = Object::new();
    cache.insert("read", Value::Number(0.0));
    cache.insert("write", Value::Number(0.0));
    let mut tokens = Object::new();
    tokens.insert("input", Value::Number(0.0));
    tokens.insert("output", Value::Number(0.0));
    tokens.insert("reasoning", Value::Number(0.0));
    tokens.insert("cache", Value::Object(cache));
    let mut time = Object::new();
    time.insert("created", Value::Number(now as f64));
    time.insert("updated", Value::Number(now as f64));
    let mut location = Object::new();
    location.insert("directory", Value::from(options.folder));
    let mut info = Object::new();
    info.insert("id", Value::from(session_id.as_str()));
    info.insert("projectID", Value::from("global"));
    info.insert(
        "title",
        Value::from(prompts::handoff_title(&handoff.from.cli).as_str()),
    );
    info.insert("agent", Value::from(agent));
    if let Some(model) = options.model {
        info.insert("model", model_json(model));
    }
    info.insert("cost", Value::Number(0.0));
    info.insert("tokens", Value::Object(tokens));
    info.insert("time", Value::Object(time));
    info.insert("location", Value::Object(location));
    let mut root = Object::new();
    root.insert("info", Value::Object(info));
    root.insert("messages", Value::Array(messages));
    stringify_json(&Value::Object(root))
}
