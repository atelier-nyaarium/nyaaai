//! Generated from schema/reminder.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct Reminder {
    pub key: Option<String>,
    pub act: Option<()>,
    pub next: Option<String>,
    pub lines: Vec<String>,
    pub verbatim: Option<()>,
}

impl Shape for Reminder {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let key = shape::optional(object, "key", at, shape::text)?;
        let act = shape::optional(object, "act", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let next = shape::optional(object, "next", at, shape::text)?;
        let lines = shape::required(object, "lines", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let verbatim = shape::optional(object, "verbatim", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            key,
            act,
            next,
            lines,
            verbatim,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.key {
            object.insert("key", Value::from(held.as_str()));
        }
        if self.act.is_some() {
            object.insert("act", Value::Bool(true));
        }
        if let Some(held) = &self.next {
            object.insert("next", Value::from(held.as_str()));
        }
        object.insert(
            "lines",
            Value::Array(
                self.lines
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if self.verbatim.is_some() {
            object.insert("verbatim", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoredLifetime {
    Passing,
    Lasting,
}

impl StoredLifetime {
    pub const ALL: [Self; 2] = [Self::Passing, Self::Lasting];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passing => "passing",
            Self::Lasting => "lasting",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for StoredLifetime {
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
pub struct StoredReminder {
    pub key: Option<String>,
    pub act: Option<()>,
    pub next: Option<String>,
    pub lines: Vec<String>,
    pub verbatim: Option<()>,
    pub lifetime: StoredLifetime,
}

impl Shape for StoredReminder {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let key = shape::optional(object, "key", at, shape::text)?;
        let act = shape::optional(object, "act", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let next = shape::optional(object, "next", at, shape::text)?;
        let lines = shape::required(object, "lines", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let verbatim = shape::optional(object, "verbatim", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let lifetime = shape::required(object, "lifetime", at, StoredLifetime::decode_at)?;
        Ok(Self {
            key,
            act,
            next,
            lines,
            verbatim,
            lifetime,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.key {
            object.insert("key", Value::from(held.as_str()));
        }
        if self.act.is_some() {
            object.insert("act", Value::Bool(true));
        }
        if let Some(held) = &self.next {
            object.insert("next", Value::from(held.as_str()));
        }
        object.insert(
            "lines",
            Value::Array(
                self.lines
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if self.verbatim.is_some() {
            object.insert("verbatim", Value::Bool(true));
        }
        object.insert("lifetime", self.lifetime.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PinnedItem {
    pub key: String,
    pub lines: Vec<String>,
    pub skill: Option<String>,
}

impl Shape for PinnedItem {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let key = shape::required(object, "key", at, shape::text)?;
        let lines = shape::required(object, "lines", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let skill = shape::optional(object, "skill", at, shape::text)?;
        Ok(Self { key, lines, skill })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("key", Value::from(self.key.as_str()));
        object.insert(
            "lines",
            Value::Array(
                self.lines
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if let Some(held) = &self.skill {
            object.insert("skill", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "Reminder" => Reminder::decode_at(value, at).map(|held| held.encode()),
        "StoredLifetime" => StoredLifetime::decode_at(value, at).map(|held| held.encode()),
        "StoredReminder" => StoredReminder::decode_at(value, at).map(|held| held.encode()),
        "PinnedItem" => PinnedItem::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
