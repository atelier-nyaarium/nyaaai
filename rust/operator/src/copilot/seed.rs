//! GitHub Copilot CLI session import files.

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::time::{Clock, iso_time};

use crate::handoff::{SeedKind, seed_messages};
use crate::prompts;

pub struct CopilotSeedOptions<'a> {
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
}

/// Versions the import is proven on.
pub const COPILOT_SEED_VERSIONS: &[&str] = &["1.0.117"];

fn text_part(text: &str) -> Value {
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    Value::Array(vec![Value::Object(part)])
}

/// Text for `copilot sessions import`; ends on an answer.
pub fn copilot_seed(handoff: &Handoff, options: &CopilotSeedOptions<'_>) -> String {
    let timestamp = iso_time(options.clock.now_ms());
    let mut rows: Vec<Value> = Vec::new();

    let mut session = Object::new();
    session.insert("type", Value::from("session"));
    session.insert("version", Value::Number(1.0));
    session.insert("externalId", Value::from(options.ids.new_id()));
    session.insert_some("createdAt", timestamp.clone().map(Value::from));
    session.insert(
        "title",
        Value::from(prompts::handoff_title(&handoff.from.cli)),
    );
    rows.push(Value::Object(session));

    for message in seed_messages(handoff) {
        let said = message.kind == SeedKind::Answer;
        let mut row = Object::new();
        row.insert("type", Value::from("message"));
        row.insert("id", Value::from(options.ids.new_id()));
        row.insert_some("timestamp", timestamp.clone().map(Value::from));
        row.insert("role", Value::from(if said { "assistant" } else { "user" }));
        row.insert("content", text_part(&message.text));
        rows.push(Value::Object(row));
    }

    rows.iter()
        .map(|row| format!("{}\n", stringify_json(row)))
        .collect()
}
