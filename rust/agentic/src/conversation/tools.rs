//! A run's tools: what the model is shown, and what the engine reads of a call before its host runs it.

use std::collections::HashMap;

use nyaaai_contract::fingerprint::fingerprint;
use nyaaai_contract::json::{Value, canonical_json, parse_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolListing};
use nyaaai_contract::shapes::step::ToolSpec;
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_contract::strict_schema::{normalize_schema, validate};

use crate::prompts::{
    MALFORMED_INPUT_FIX, UNKNOWN_TOOL_FIX, invalid_input_fix, malformed_input, unknown_tool,
};
use crate::schema_projection::{clean_schema, nullable_optionals, without_nulls};
use crate::tools::render::{answer_of, failed, issue_lines};

/// A call's input, or the refusal the model is told.
#[derive(Debug, Clone, PartialEq)]
pub enum CheckedInput {
    Ok(Value),
    Refused(Box<ToolAnswer>),
}

/// A listing with the schema its calls are read against.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub listing: ToolListing,
    pub schema: Value,
    /// Fingerprint of what the model is shown of it.
    pub shape: String,
}

/// Tools by name, in listing order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listed {
    tools: Vec<Tool>,
    at: HashMap<String, usize>,
}

impl Listed {
    pub fn get(&self, name: &str) -> Option<&Tool> {
        self.at.get(name).map(|at| &self.tools[*at])
    }

    pub fn contains(&self, name: &str) -> bool {
        self.at.contains_key(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tool> {
        self.tools.iter()
    }

    /// A repeated name keeps its first place.
    fn insert(&mut self, tool: Tool) {
        match self.at.get(&tool.listing.name) {
            Some(at) => self.tools[*at] = tool,
            None => {
                self.at.insert(tool.listing.name.clone(), self.tools.len());
                self.tools.push(tool);
            }
        }
    }
}

fn spec_of(tool: &ToolListing) -> ToolSpec {
    ToolSpec {
        name: tool.name.clone(),
        description: tool.description.clone(),
        parameters: nullable_optionals(&clean_schema(&tool.input_schema)),
    }
}

pub fn tool_specs(listings: &[ToolListing]) -> Vec<ToolSpec> {
    listings.iter().map(spec_of).collect()
}

/// Fingerprint of what a model is shown of a tool: its name, description and parameters.
pub fn shape_of(listing: &ToolListing) -> String {
    fingerprint(&[canonical_json(&spec_of(listing).encode())])
}

pub fn tools_of(listings: &[ToolListing]) -> Listed {
    let mut listed = Listed::default();
    for listing in listings {
        listed.insert(Tool {
            listing: listing.clone(),
            schema: normalize_schema(&Value::Object(listing.input_schema.clone())),
            shape: shape_of(listing),
        });
    }
    listed
}

/// The engine answers its calls; no host runs them.
pub fn answers_itself(listing: &ToolListing) -> bool {
    listing.parks.is_some() || listing.searches.is_some() || listing.reloads.is_some()
}

pub fn refusal(code: &str, message: String, fix: String) -> ToolAnswer {
    answer_of(failed(
        CallStatus::Refused,
        ToolFailure {
            code: code.to_owned(),
            message,
            fix,
        },
    ))
}

/// The answer to a call that names no listed tool.
pub fn unknown_answer(name: &str) -> ToolAnswer {
    refusal(
        "unknownTool",
        unknown_tool(name),
        UNKNOWN_TOOL_FIX.to_owned(),
    )
}

/// A call's input, parsed for the nullable projection. Its host checks it against the schema.
pub fn parsed_input(tool: &Tool, arguments_text: &str) -> CheckedInput {
    let name = tool.listing.name.as_str();
    let Some(parsed) = parse_json(arguments_text) else {
        return CheckedInput::Refused(Box::new(refusal(
            "malformedInput",
            malformed_input(name),
            MALFORMED_INPUT_FIX.to_owned(),
        )));
    };
    CheckedInput::Ok(without_nulls(&tool.schema, &parsed))
}

/// As `parsed_input`, then held to the schema: for a call the engine answers, and for a read it may run again.
pub fn checked_input(tool: &Tool, arguments_text: &str) -> CheckedInput {
    let input = match parsed_input(tool, arguments_text) {
        CheckedInput::Ok(input) => input,
        refused => return refused,
    };
    let issues = validate(&tool.schema, &input);
    if issues.is_empty() {
        return CheckedInput::Ok(input);
    }
    CheckedInput::Refused(Box::new(refusal(
        "invalidInput",
        issue_lines(&issues).join("\n"),
        invalid_input_fix(&tool.listing.name),
    )))
}
