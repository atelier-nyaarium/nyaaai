//! Generated from schema/tool.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Record, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDescriptor {
    pub name: String,
    pub description: String,
    pub input_schema: Record<Value>,
    pub concurrent: Option<()>,
    pub parks: Option<()>,
    pub restores: Option<()>,
    pub pinned: Option<()>,
    pub searches: Option<()>,
    pub reloads: Option<()>,
    pub source: String,
    pub output_schema: Record<Value>,
    pub read_only: Option<()>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ToolDescriptor {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let description = shape::required(object, "description", at, shape::text)?;
        let input_schema = shape::required(object, "inputSchema", at, |value, at| {
            shape::record(value, at, shape::any)
        })?;
        let concurrent = shape::optional(object, "concurrent", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let parks = shape::optional(object, "parks", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let restores = shape::optional(object, "restores", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let pinned = shape::optional(object, "pinned", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let searches = shape::optional(object, "searches", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let reloads = shape::optional(object, "reloads", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let source = shape::required(object, "source", at, shape::text)?;
        let output_schema = shape::required(object, "outputSchema", at, |value, at| {
            shape::record(value, at, shape::any)
        })?;
        let read_only = shape::optional(object, "readOnly", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            name,
            description,
            input_schema,
            concurrent,
            parks,
            restores,
            pinned,
            searches,
            reloads,
            source,
            output_schema,
            read_only,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("description", Value::from(self.description.as_str()));
        object.insert(
            "inputSchema",
            shape::record_value(&self.input_schema, |held| held.clone()),
        );
        if self.concurrent.is_some() {
            object.insert("concurrent", Value::Bool(true));
        }
        if self.parks.is_some() {
            object.insert("parks", Value::Bool(true));
        }
        if self.restores.is_some() {
            object.insert("restores", Value::Bool(true));
        }
        if self.pinned.is_some() {
            object.insert("pinned", Value::Bool(true));
        }
        if self.searches.is_some() {
            object.insert("searches", Value::Bool(true));
        }
        if self.reloads.is_some() {
            object.insert("reloads", Value::Bool(true));
        }
        object.insert("source", Value::from(self.source.as_str()));
        object.insert(
            "outputSchema",
            shape::record_value(&self.output_schema, |held| held.clone()),
        );
        if self.read_only.is_some() {
            object.insert("readOnly", Value::Bool(true));
        }
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolFailure {
    pub code: String,
    pub message: String,
    pub fix: String,
}

impl Shape for ToolFailure {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let code = shape::required(object, "code", at, shape::text)?;
        let message = shape::required(object, "message", at, shape::text)?;
        let fix = shape::required(object, "fix", at, shape::text)?;
        Ok(Self { code, message, fix })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("code", Value::from(self.code.as_str()));
        object.insert("message", Value::from(self.message.as_str()));
        object.insert("fix", Value::from(self.fix.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutcome {
    pub status: crate::shapes::thread::CallStatus,
    pub value: Option<Value>,
    pub error: Option<ToolFailure>,
    pub effect: Option<crate::shapes::thread::CallEffect>,
    pub note: Option<String>,
    pub issues: Option<Vec<String>>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ToolOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let status = shape::required(
            object,
            "status",
            at,
            crate::shapes::thread::CallStatus::decode_at,
        )?;
        let value_field = shape::optional(object, "value", at, shape::any)?;
        let error = shape::optional(object, "error", at, ToolFailure::decode_at)?;
        let effect = shape::optional(
            object,
            "effect",
            at,
            crate::shapes::thread::CallEffect::decode_at,
        )?;
        let note = shape::optional(object, "note", at, shape::text)?;
        let issues = shape::optional(object, "issues", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            status,
            value: value_field,
            error,
            effect,
            note,
            issues,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("status", self.status.encode());
        if let Some(held) = &self.value {
            object.insert("value", held.clone());
        }
        if let Some(held) = &self.error {
            object.insert("error", held.encode());
        }
        if let Some(held) = &self.effect {
            object.insert("effect", held.encode());
        }
        if let Some(held) = &self.note {
            object.insert("note", Value::from(held.as_str()));
        }
        if let Some(held) = &self.issues {
            object.insert(
                "issues",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "ToolDescriptor" => ToolDescriptor::decode_at(value, at).map(|held| held.encode()),
        "ToolFailure" => ToolFailure::decode_at(value, at).map(|held| held.encode()),
        "ToolOutcome" => ToolOutcome::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
