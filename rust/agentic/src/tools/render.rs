//! What a model reads of a call's outcome.

use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::number::number_text;
use nyaaai_contract::shape::PathPart;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolAnswerError, ToolAnswerResult};
use nyaaai_contract::shapes::thread::{CallEffect, CallStatus};
use nyaaai_contract::shapes::tool::{ToolFailure, ToolOutcome};
use nyaaai_contract::strict_schema::Issue;

use crate::prompts::{refusal_text, written_before};

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub text: String,
    pub is_error: bool,
    /// For a door that carries structured values. Absent beside a note or issues.
    pub structured: Option<Object>,
}

////////////////////////////////
//  Functions & Helpers

fn path_text(path: &[PathPart]) -> String {
    path.iter()
        .map(|part| match part {
            PathPart::Key(key) => key.clone(),
            PathPart::Index(index) => number_text(*index as f64),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// One line an issue, its path first.
pub fn issue_lines(issues: &[Issue]) -> Vec<String> {
    issues
        .iter()
        .map(|issue| {
            let path = path_text(&issue.path);
            if path.is_empty() {
                format!("{}.", issue.message)
            } else {
                format!("{path}: {}.", issue.message)
            }
        })
        .collect()
}

pub fn failed(status: CallStatus, error: ToolFailure) -> ToolOutcome {
    ToolOutcome {
        status,
        value: None,
        error: Some(error),
        effect: None,
        note: None,
        issues: None,
        slots: None,
    }
}

/// A string value is its own text; any other is JSON.
fn value_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(value) => stringify_json(value),
        None => stringify_json(&Value::Null),
    }
}

/// The value, or the failure with its fix and what it wrote first; then the issues; then the note.
pub fn rendered(outcome: &ToolOutcome) -> Rendered {
    let is_error = outcome.status != CallStatus::Ok;
    let mut parts = vec![match (&outcome.error, is_error) {
        (Some(error), true) => refusal_text(&error.message, &error.fix),
        _ => value_text(outcome.value.as_ref()),
    }];
    if let (true, Some(CallEffect::Written(written))) = (is_error, &outcome.effect) {
        parts.push(written_before(&written.files.join(", ")));
    }
    if let Some(issues) = outcome.issues.as_ref().filter(|issues| !issues.is_empty()) {
        parts.push(issues.join("\n"));
    }
    if let Some(note) = &outcome.note {
        parts.push(note.clone());
    }
    let text = parts.join("\n\n");
    if is_error || parts.len() > 1 {
        return Rendered {
            text,
            is_error,
            structured: None,
        };
    }
    let structured = match &outcome.value {
        Some(Value::Object(object)) => object.clone(),
        value => {
            let mut object = Object::new();
            object.insert("output", value.clone().unwrap_or(Value::Null));
            object
        }
    };
    Rendered {
        text,
        is_error,
        structured: Some(structured),
    }
}

/// The outcome as a run stores it.
pub fn answer_of(outcome: ToolOutcome) -> ToolAnswer {
    let Rendered { text, is_error, .. } = rendered(&outcome);
    ToolAnswer {
        status: outcome.status,
        effect: outcome.effect,
        error: outcome.error.map(|error| ToolAnswerError {
            code: error.code,
            message: error.message,
            fix: error.fix,
        }),
        result: ToolAnswerResult { text, is_error },
        slots: outcome.slots,
    }
}
