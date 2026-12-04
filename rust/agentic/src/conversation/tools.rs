//! A run's tools: what the model is shown, and the check of a call's input before the host runs it.

use std::collections::HashMap;

use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::number::number_text;
use nyaaai_contract::shape::PathPart;
use nyaaai_contract::shapes::conversation::{
    ToolAnswer, ToolAnswerError, ToolAnswerResult, ToolListing,
};
use nyaaai_contract::shapes::step::ToolSpec;
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::strict_schema::{Issue, normalize_schema, validate};

use crate::prompts::{
    MALFORMED_INPUT_FIX, UNKNOWN_TOOL_FIX, invalid_input_fix, malformed_input, refusal_text,
    unknown_tool,
};
use crate::schema_projection::{clean_schema, nullable_optionals, without_nulls};

/// A call's input, or the refusal the model is told.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckedInput {
    Ok(Value),
    Refused(Box<ToolAnswer>),
}

/// A listing with the schema its calls are checked against.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub listing: ToolListing,
    pub schema: Value,
}

pub fn tool_specs(listings: &[ToolListing]) -> Vec<ToolSpec> {
    listings
        .iter()
        .map(|tool| ToolSpec {
            name: tool.name.clone(),
            description: tool.description.clone(),
            parameters: nullable_optionals(&clean_schema(&tool.input_schema)),
        })
        .collect()
}

pub fn tools_of(listings: &[ToolListing]) -> HashMap<String, Tool> {
    listings
        .iter()
        .map(|listing| {
            let schema = normalize_schema(&Value::Object(listing.input_schema.clone()));
            (
                listing.name.clone(),
                Tool {
                    listing: listing.clone(),
                    schema,
                },
            )
        })
        .collect()
}

fn refusal(code: &str, message: String, fix: String) -> CheckedInput {
    CheckedInput::Refused(Box::new(ToolAnswer {
        status: CallStatus::Refused,
        effect: None,
        result: ToolAnswerResult {
            text: refusal_text(&message, &fix),
            is_error: true,
        },
        error: Some(ToolAnswerError {
            code: code.to_owned(),
            message,
            fix,
        }),
        slots: None,
    }))
}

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

/// A call's input, parsed and held to its listing's schema; else the refusal the model is told.
pub fn checked_input(tool: Option<&Tool>, name: &str, arguments_text: &str) -> CheckedInput {
    let Some(tool) = tool else {
        return refusal(
            "unknownTool",
            unknown_tool(name),
            UNKNOWN_TOOL_FIX.to_owned(),
        );
    };
    let Some(parsed) = parse_json(arguments_text) else {
        return refusal(
            "malformedInput",
            malformed_input(name),
            MALFORMED_INPUT_FIX.to_owned(),
        );
    };
    let input = without_nulls(&tool.schema, &parsed);
    let issues = validate(&tool.schema, &input);
    if issues.is_empty() {
        return CheckedInput::Ok(input);
    }
    refusal(
        "invalidInput",
        issue_lines(&issues).join("\n"),
        invalid_input_fix(name),
    )
}
