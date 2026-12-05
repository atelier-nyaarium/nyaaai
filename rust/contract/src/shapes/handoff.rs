//! Generated from schema/handoff.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffSource {
    pub cli: String,
    pub session_id: Option<String>,
    pub version: Option<String>,
    pub path: Option<String>,
}

impl Shape for HandoffSource {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let cli = shape::required(object, "cli", at, shape::text)?;
        let session_id = shape::optional(object, "sessionId", at, shape::text)?;
        let version = shape::optional(object, "version", at, shape::text)?;
        let path = shape::optional(object, "path", at, shape::text)?;
        Ok(Self {
            cli,
            session_id,
            version,
            path,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("cli", Value::from(self.cli.as_str()));
        if let Some(held) = &self.session_id {
            object.insert("sessionId", Value::from(held.as_str()));
        }
        if let Some(held) = &self.version {
            object.insert("version", Value::from(held.as_str()));
        }
        if let Some(held) = &self.path {
            object.insert("path", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HandoffEntry {
    Message(HandoffEntryMessage),
    Answer(HandoffEntryAnswer),
    Call(HandoffEntryCall),
}

impl HandoffEntry {
    pub const TAGS: &[&str] = &["message", "answer", "call"];
}

impl Shape for HandoffEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "message" => HandoffEntryMessage::decode_at(value, at).map(Self::Message),
            "answer" => HandoffEntryAnswer::decode_at(value, at).map(Self::Answer),
            "call" => HandoffEntryCall::decode_at(value, at).map(Self::Call),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Message(held) => held.encode(),
            Self::Answer(held) => held.encode(),
            Self::Call(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffEntryMessage {
    pub text: String,
    pub time: Option<String>,
    pub origin: Option<String>,
}

impl Shape for HandoffEntryMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "message")
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        let time = shape::optional(object, "time", at, shape::text)?;
        let origin = shape::optional(object, "origin", at, shape::text)?;
        Ok(Self { text, time, origin })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("message"));
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.time {
            object.insert("time", Value::from(held.as_str()));
        }
        if let Some(held) = &self.origin {
            object.insert("origin", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffEntryAnswer {
    pub text: String,
}

impl Shape for HandoffEntryAnswer {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "answer")
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self { text })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("answer"));
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffEntryCall {
    pub name: String,
    pub input: String,
    pub result: Option<String>,
    pub failed: Option<()>,
}

impl Shape for HandoffEntryCall {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "call")
        })?;
        let name = shape::required(object, "name", at, shape::text)?;
        let input = shape::required(object, "input", at, shape::text)?;
        let result = shape::optional(object, "result", at, shape::text)?;
        let failed = shape::optional(object, "failed", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            name,
            input,
            result,
            failed,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("call"));
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("input", Value::from(self.input.as_str()));
        if let Some(held) = &self.result {
            object.insert("result", Value::from(held.as_str()));
        }
        if self.failed.is_some() {
            object.insert("failed", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Handoff {
    pub from: HandoffSource,
    pub summary: Option<String>,
    pub entries: Vec<HandoffEntry>,
    pub files: Vec<String>,
    pub left: u64,
    pub unfinished: bool,
}

impl Shape for Handoff {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let from = shape::required(object, "from", at, HandoffSource::decode_at)?;
        let summary = shape::optional(object, "summary", at, shape::text)?;
        let entries = shape::required(object, "entries", at, |value, at| {
            shape::list(value, at, HandoffEntry::decode_at)
        })?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let left = shape::required(object, "left", at, shape::natural)?;
        let unfinished = shape::required(object, "unfinished", at, shape::flag)?;
        Ok(Self {
            from,
            summary,
            entries,
            files,
            left,
            unfinished,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("from", self.from.encode());
        if let Some(held) = &self.summary {
            object.insert("summary", Value::from(held.as_str()));
        }
        object.insert(
            "entries",
            Value::Array(self.entries.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert("left", Value::Number(self.left as f64));
        object.insert("unfinished", Value::Bool(self.unfinished));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandoffRefusal {
    NoConversation,
    UnreadableRows,
}

impl HandoffRefusal {
    pub const ALL: [Self; 2] = [Self::NoConversation, Self::UnreadableRows];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoConversation => "no_conversation",
            Self::UnreadableRows => "unreadable_rows",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for HandoffRefusal {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        value
            .as_str()
            .and_then(Self::parse)
            .ok_or_else(|| shape::refused(at, "not one of the values"))
    }

    fn encode(&self) -> Value {
        Value::from(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffRefused {
    pub reason: HandoffRefusal,
    pub detail: String,
}

impl Shape for HandoffRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        let reason = shape::required(object, "reason", at, HandoffRefusal::decode_at)?;
        let detail = shape::required(object, "detail", at, shape::text)?;
        Ok(Self { reason, detail })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("reason", self.reason.encode());
        object.insert("detail", Value::from(self.detail.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandoffMade {
    pub handoff: Handoff,
}

impl Shape for HandoffMade {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let handoff = shape::required(object, "handoff", at, Handoff::decode_at)?;
        Ok(Self { handoff })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("handoff", self.handoff.encode());
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "HandoffSource" => HandoffSource::decode_at(value, at).map(|held| held.encode()),
        "HandoffEntry" => HandoffEntry::decode_at(value, at).map(|held| held.encode()),
        "Handoff" => Handoff::decode_at(value, at).map(|held| held.encode()),
        "HandoffRefusal" => HandoffRefusal::decode_at(value, at).map(|held| held.encode()),
        "HandoffRefused" => HandoffRefused::decode_at(value, at).map(|held| held.encode()),
        "HandoffMade" => HandoffMade::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
