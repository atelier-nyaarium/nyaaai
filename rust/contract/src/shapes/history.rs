//! Generated from schema/history.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryCall {
    pub index: u64,
    pub wire_id: Option<String>,
    pub tool: String,
    pub arguments: String,
    pub result: String,
    pub is_error: bool,
    pub unsettled: Option<()>,
    pub effect: Option<crate::shapes::thread::CallEffect>,
}

impl Shape for HistoryCall {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "call")
        })?;
        let index = shape::required(object, "index", at, shape::natural)?;
        let wire_id = shape::optional(object, "wireId", at, shape::text)?;
        let tool = shape::required(object, "tool", at, shape::text)?;
        let arguments = shape::required(object, "arguments", at, shape::text)?;
        let result = shape::required(object, "result", at, shape::text)?;
        let is_error = shape::required(object, "isError", at, shape::flag)?;
        let unsettled = shape::optional(object, "unsettled", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let effect = shape::optional(
            object,
            "effect",
            at,
            crate::shapes::thread::CallEffect::decode_at,
        )?;
        Ok(Self {
            index,
            wire_id,
            tool,
            arguments,
            result,
            is_error,
            unsettled,
            effect,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("call"));
        object.insert("index", Value::Number(self.index as f64));
        if let Some(held) = &self.wire_id {
            object.insert("wireId", Value::from(held.as_str()));
        }
        object.insert("tool", Value::from(self.tool.as_str()));
        object.insert("arguments", Value::from(self.arguments.as_str()));
        object.insert("result", Value::from(self.result.as_str()));
        object.insert("isError", Value::Bool(self.is_error));
        if self.unsettled.is_some() {
            object.insert("unsettled", Value::Bool(true));
        }
        if let Some(held) = &self.effect {
            object.insert("effect", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HistoryPart {
    Text(crate::shapes::step::TextPart),
    Thought(crate::shapes::step::ThoughtPart),
    Call(HistoryCall),
}

impl HistoryPart {
    pub const TAGS: &[&str] = &["text", "thought", "call"];
}

impl Shape for HistoryPart {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "text" => crate::shapes::step::TextPart::decode_at(value, at).map(Self::Text),
            "thought" => crate::shapes::step::ThoughtPart::decode_at(value, at).map(Self::Thought),
            "call" => HistoryCall::decode_at(value, at).map(Self::Call),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Text(held) => held.encode(),
            Self::Thought(held) => held.encode(),
            Self::Call(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryStep {
    pub id: String,
    pub producer: HistoryStepProducer,
    pub parts: Vec<HistoryPart>,
    pub thoughts_retired: Option<()>,
}

impl Shape for HistoryStep {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let producer = shape::required(object, "producer", at, HistoryStepProducer::decode_at)?;
        let parts = shape::required(object, "parts", at, |value, at| {
            shape::list(value, at, HistoryPart::decode_at)
        })?;
        let thoughts_retired = shape::optional(object, "thoughtsRetired", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            id,
            producer,
            parts,
            thoughts_retired,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("producer", self.producer.encode());
        object.insert(
            "parts",
            Value::Array(self.parts.iter().map(|held| held.encode()).collect()),
        );
        if self.thoughts_retired.is_some() {
            object.insert("thoughtsRetired", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryStepProducer {
    pub model: String,
    pub host: Option<String>,
}

impl Shape for HistoryStepProducer {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let model = shape::required(object, "model", at, shape::text)?;
        let host = shape::optional(object, "host", at, shape::text)?;
        Ok(Self { model, host })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("model", Value::from(self.model.as_str()));
        if let Some(held) = &self.host {
            object.insert("host", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryMessages {
    pub after: Option<String>,
    pub last: Option<()>,
    pub messages: Vec<HistoryMessagesMessagesItem>,
}

impl Shape for HistoryMessages {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let after = shape::optional(object, "after", at, shape::text)?;
        let last = shape::optional(object, "last", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let messages = shape::required(object, "messages", at, |value, at| {
            shape::list(value, at, HistoryMessagesMessagesItem::decode_at)
        })?;
        Ok(Self {
            after,
            last,
            messages,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        if self.last.is_some() {
            object.insert("last", Value::Bool(true));
        }
        object.insert(
            "messages",
            Value::Array(self.messages.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryMessagesMessagesItem {
    pub id: String,
    pub engine: Option<()>,
    pub text: String,
    pub files: Option<String>,
    pub reminders: Option<Vec<crate::shapes::reminder::StoredReminder>>,
}

impl Shape for HistoryMessagesMessagesItem {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let engine = shape::optional(object, "engine", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        let files = shape::optional(object, "files", at, shape::text)?;
        let reminders = shape::optional(object, "reminders", at, |value, at| {
            shape::list(
                value,
                at,
                crate::shapes::reminder::StoredReminder::decode_at,
            )
        })?;
        Ok(Self {
            id,
            engine,
            text,
            files,
            reminders,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        if self.engine.is_some() {
            object.insert("engine", Value::Bool(true));
        }
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.files {
            object.insert("files", Value::from(held.as_str()));
        }
        if let Some(held) = &self.reminders {
            object.insert(
                "reminders",
                Value::Array(held.iter().map(|held| held.encode()).collect()),
            );
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRun {
    pub run_id: String,
    pub messages: Vec<HistoryMessages>,
    pub steps: Vec<HistoryStep>,
}

impl Shape for HistoryRun {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let messages = shape::required(object, "messages", at, |value, at| {
            shape::list(value, at, HistoryMessages::decode_at)
        })?;
        let steps = shape::required(object, "steps", at, |value, at| {
            shape::list(value, at, HistoryStep::decode_at)
        })?;
        Ok(Self {
            run_id,
            messages,
            steps,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert(
            "messages",
            Value::Array(self.messages.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "steps",
            Value::Array(self.steps.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRead {
    pub id: String,
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
    pub text: String,
    pub is_error: bool,
    pub effect: Option<crate::shapes::thread::CallEffect>,
}

impl Shape for HistoryRead {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let call_id = shape::required(object, "callId", at, shape::text)?;
        let tool = shape::required(object, "tool", at, shape::text)?;
        let arguments = shape::required(object, "arguments", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let is_error = shape::required(object, "isError", at, shape::flag)?;
        let effect = shape::optional(
            object,
            "effect",
            at,
            crate::shapes::thread::CallEffect::decode_at,
        )?;
        Ok(Self {
            id,
            call_id,
            tool,
            arguments,
            text,
            is_error,
            effect,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("callId", Value::from(self.call_id.as_str()));
        object.insert("tool", Value::from(self.tool.as_str()));
        object.insert("arguments", Value::from(self.arguments.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        object.insert("isError", Value::Bool(self.is_error));
        if let Some(held) = &self.effect {
            object.insert("effect", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct History {
    pub runs: Vec<HistoryRun>,
    pub summary: Option<HistorySummary>,
    pub covers: crate::shapes::thread::Coverage,
    pub restored: Vec<HistoryRead>,
    pub head: Option<String>,
}

impl Shape for History {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let runs = shape::required(object, "runs", at, |value, at| {
            shape::list(value, at, HistoryRun::decode_at)
        })?;
        let summary = shape::optional(object, "summary", at, HistorySummary::decode_at)?;
        let covers = shape::required(
            object,
            "covers",
            at,
            crate::shapes::thread::Coverage::decode_at,
        )?;
        let restored = shape::required(object, "restored", at, |value, at| {
            shape::list(value, at, HistoryRead::decode_at)
        })?;
        let head = shape::optional(object, "head", at, shape::text)?;
        Ok(Self {
            runs,
            summary,
            covers,
            restored,
            head,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "runs",
            Value::Array(self.runs.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.summary {
            object.insert("summary", held.encode());
        }
        object.insert("covers", self.covers.encode());
        object.insert(
            "restored",
            Value::Array(self.restored.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.head {
            object.insert("head", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistorySummary {
    pub id: String,
    pub text: String,
}

impl Shape for HistorySummary {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self { id, text })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VisibleFile {
    pub file: String,
    pub scope: Option<String>,
    pub whole: bool,
    pub hash: Option<String>,
    pub held: Option<Vec<String>>,
}

impl Shape for VisibleFile {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, shape::text)?;
        let scope = shape::optional(object, "scope", at, shape::text)?;
        let whole = shape::required(object, "whole", at, shape::flag)?;
        let hash = shape::optional(object, "hash", at, shape::text)?;
        let held_field = shape::optional(object, "held", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self {
            file,
            scope,
            whole,
            hash,
            held: held_field,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        if let Some(held) = &self.scope {
            object.insert("scope", Value::from(held.as_str()));
        }
        object.insert("whole", Value::Bool(self.whole));
        if let Some(held) = &self.hash {
            object.insert("hash", Value::from(held.as_str()));
        }
        if let Some(held) = &self.held {
            object.insert(
                "held",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "HistoryCall" => HistoryCall::decode_at(value, at).map(|held| held.encode()),
        "HistoryPart" => HistoryPart::decode_at(value, at).map(|held| held.encode()),
        "HistoryStep" => HistoryStep::decode_at(value, at).map(|held| held.encode()),
        "HistoryMessages" => HistoryMessages::decode_at(value, at).map(|held| held.encode()),
        "HistoryRun" => HistoryRun::decode_at(value, at).map(|held| held.encode()),
        "HistoryRead" => HistoryRead::decode_at(value, at).map(|held| held.encode()),
        "History" => History::decode_at(value, at).map(|held| held.encode()),
        "VisibleFile" => VisibleFile::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
