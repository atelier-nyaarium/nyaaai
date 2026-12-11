//! GitHub Copilot CLI session import files.

use nyaaai_contract::handoff::{SeedKind, seed_title, seed_turns};
use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::time::{Clock, iso_time};

pub struct CopilotSeedOptions<'a> {
    pub ids: &'a dyn Ids,
    pub clock: &'a dyn Clock,
}

/// Versions the import is proven on.
pub const COPILOT_SEED_VERSIONS: &[&str] = &["1.0.117", "1.0.124"];

const TOOL_NAME_MAX: usize = 128;

fn text_part(text: &str) -> Value {
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    Value::Array(vec![Value::Object(part)])
}

fn is_name_char(char: char) -> bool {
    char.is_ascii_alphanumeric() || matches!(char, '_' | '.' | '-')
}

/// The import refuses any other name.
fn tool_name(name: &str) -> String {
    name.chars()
        .take(TOOL_NAME_MAX)
        .map(|char| if is_name_char(char) { char } else { '_' })
        .collect()
}

/// Text for `copilot sessions import`. Past calls are its own records. Ends on an answer.
pub fn copilot_seed(handoff: &Handoff, options: &CopilotSeedOptions<'_>) -> String {
    let timestamp = iso_time(options.clock.now_ms());
    let mut rows: Vec<Value> = Vec::new();

    let mut session = Object::new();
    session.insert("type", Value::from("session"));
    session.insert("version", Value::Number(1.0));
    session.insert("externalId", Value::from(options.ids.new_id()));
    session.insert_some("createdAt", timestamp.clone().map(Value::from));
    session.insert("title", Value::from(seed_title(handoff)));
    rows.push(Value::Object(session));

    for turn in seed_turns(handoff) {
        let said = turn.kind == SeedKind::Answer;
        let mut row = Object::new();
        row.insert("type", Value::from("message"));
        row.insert("id", Value::from(options.ids.new_id()));
        row.insert_some("timestamp", timestamp.clone().map(Value::from));
        row.insert("role", Value::from(if said { "assistant" } else { "user" }));
        row.insert("content", text_part(&turn.text));
        rows.push(Value::Object(row));
        if !said {
            continue;
        }
        let ids: Vec<String> = turn.calls.iter().map(|_| options.ids.new_id()).collect();
        for (call, id) in turn.calls.iter().zip(&ids) {
            let mut row = Object::new();
            row.insert("type", Value::from("tool-call"));
            row.insert("id", Value::from(id.as_str()));
            row.insert_some("timestamp", timestamp.clone().map(Value::from));
            row.insert("name", Value::from(tool_name(&call.name)));
            row.insert("arguments", Value::Object(call.input.clone()));
            rows.push(Value::Object(row));
        }
        for (call, id) in turn.calls.iter().zip(&ids) {
            if call.open {
                continue;
            }
            let mut row = Object::new();
            row.insert("type", Value::from("tool-result"));
            row.insert("id", Value::from(options.ids.new_id()));
            row.insert_some("timestamp", timestamp.clone().map(Value::from));
            row.insert("toolCallId", Value::from(id.as_str()));
            row.insert("success", Value::Bool(!call.failed));
            if call.failed {
                let mut error = Object::new();
                error.insert("message", Value::from(call.result.as_str()));
                row.insert("error", Value::Object(error));
            } else {
                row.insert("content", Value::from(call.result.as_str()));
            }
            rows.push(Value::Object(row));
        }
    }

    rows.iter()
        .map(|row| format!("{}\n", stringify_json(row)))
        .collect()
}
