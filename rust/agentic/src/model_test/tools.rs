//! The model tester's tools, on a tool host.

use std::sync::{Arc, LazyLock};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolCall, ToolListing};
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_contract::text::ascii_lower;

use super::listings;
use super::types::{TalkTools, TestError, TesterTools};
use crate::tools::declare::{READER, declared};
use crate::tools::host::ToolHost;
use crate::tools::tool::{
    Bound, Declared, Envelope, HostOptions, HostPorts, Invocation, Mount, Ran, Resolved, Rule,
    Thrown, Tool,
};

////////////////////////////////
//  Interfaces & Types

pub struct TesterDescriptors {
    pub calculate_ratio: Declared,
    pub read_note: Declared,
}

struct RatioTool {
    rules: Vec<Rule>,
}

struct NoteTool;

struct Unbound;

struct Hosted(ToolHost<(), ()>);

////////////////////////////////
//  Constants

const NOTES: [(&str, &str); 1] = [("notes/TODO.md", "foo\nbar\nbaz")];

pub static TESTER_DESCRIPTORS: LazyLock<TesterDescriptors> = LazyLock::new(|| TesterDescriptors {
    calculate_ratio: declared(
        "calculate_ratio",
        listings::calculate_ratio::DESCRIPTION,
        listings::calculate_ratio::INPUT,
        listings::calculate_ratio::OUTPUT,
        READER,
    ),
    read_note: declared(
        "read_note",
        listings::read_note::DESCRIPTION,
        listings::read_note::INPUT,
        listings::read_note::OUTPUT,
        READER,
    ),
});

/// Refuses a zero denominator.
pub const DENOMINATOR_ZERO: &str = "Denominator cannot be zero";

////////////////////////////////
//  Functions & Helpers

fn number_at(input: &Value, key: &str) -> f64 {
    input.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn valued(value: Object) -> Result<Ran, Thrown> {
    Ok(Ran::Value {
        value: Value::Object(value),
        effect: None,
        note: None,
        slots: None,
    })
}

impl Tool<()> for RatioTool {
    fn descriptor(&self) -> &Declared {
        &TESTER_DESCRIPTORS.calculate_ratio
    }

    fn rules(&self) -> &[Rule] {
        &self.rules
    }

    fn run(&self, input: Value, _call: Invocation<()>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        let numerator = number_at(&input, "numerator");
        let denominator = number_at(&input, "denominator");
        let value = numerator / denominator;
        let mut answer = Object::new();
        answer.insert("value", Value::Number(value));
        answer.insert(
            "message",
            Value::String(format!(
                "{} / {} = {}",
                number_text(numerator),
                number_text(denominator),
                number_text(value)
            )),
        );
        Box::pin(async move { valued(answer) })
    }
}

impl Tool<()> for NoteTool {
    fn descriptor(&self) -> &Declared {
        &TESTER_DESCRIPTORS.read_note
    }

    fn run(&self, input: Value, _call: Invocation<()>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        let path = input
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let ran = match NOTES.iter().find(|(name, _)| *name == path) {
            Some((_, text)) => {
                let mut answer = Object::new();
                answer.insert("path", Value::String(path));
                answer.insert("text", Value::String((*text).to_owned()));
                valued(answer)
            }
            None => {
                let named = NOTES
                    .iter()
                    .find(|(name, _)| ascii_lower(name) == ascii_lower(&path));
                let names: Vec<&str> = NOTES.iter().map(|(name, _)| *name).collect();
                Ok(Ran::Failure {
                    error: ToolFailure {
                        code: "missing".to_owned(),
                        message: format!("`{path}` doesn't exist."),
                        fix: match named {
                            None => format!("Notes: {}.", names.join(", ")),
                            Some((name, _)) => format!("Did you mean `{name}`?"),
                        },
                    },
                    effect: None,
                    slots: None,
                })
            }
        };
        Box::pin(async move { ran })
    }
}

impl HostPorts<(), ()> for Unbound {
    fn resolve(
        &self,
        _envelope: &Envelope<()>,
    ) -> BoxFuture<'static, Result<Resolved<()>, Thrown>> {
        Box::pin(async {
            Ok(Resolved::Bound(Bound {
                context: (),
                cancel: None,
                release: None,
            }))
        })
    }
}

impl TalkTools for Hosted {
    fn listings(&self) -> Vec<ToolListing> {
        self.0.listings()
    }

    fn call(&self, call: &ToolCall, cancel: &CancelToken) -> BoxFuture<'static, ToolAnswer> {
        self.0.answer((), call, cancel)
    }
}

fn hosted() -> Result<Arc<dyn TalkTools>, TestError> {
    let host = ToolHost::new(HostOptions {
        ports: Arc::new(Unbound),
        max_input_bytes: None,
        on_change: None,
    });
    let ratio = RatioTool {
        rules: vec![Rule {
            message: DENOMINATOR_ZERO.to_owned(),
            holds: Arc::new(|input: &Value| number_at(input, "denominator") != 0.0),
        }],
    };
    host.mount(Mount {
        source: "tester".to_owned(),
        tools: vec![Arc::new(ratio), Arc::new(NoteTool)],
        answered: Vec::new(),
        read_only: false,
    })
    .map_err(|_| TestError::Message("The tester's tools do not mount.".to_owned()))?;
    Ok(Arc::new(Hosted(host)))
}

/// A fresh host per call of `tools`.
pub fn tester_tools() -> TesterTools {
    TesterTools {
        tools: Arc::new(hosted),
        note_tool: TESTER_DESCRIPTORS.read_note.listing.name.clone(),
        ratio_tool: TESTER_DESCRIPTORS.calculate_ratio.listing.name.clone(),
    }
}
