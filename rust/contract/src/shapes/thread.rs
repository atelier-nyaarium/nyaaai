//! Generated from schema/thread.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Record, Value};
use crate::shape::{self, Path, Refused, Shape};

use super::thread_hooks as hooks;

pub type Slots = Record<Value>;

pub fn decode_slots(value: &Value, at: &mut Path) -> Result<Slots, Refused> {
    shape::record(value, at, shape::any)
}

pub fn encode_slots(held: &Slots) -> Value {
    shape::record_value(held, |held| held.clone())
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepTokens {
    pub input: f64,
    pub output: f64,
    pub cached: Option<f64>,
}

impl Shape for StepTokens {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let input = shape::required(object, "input", at, shape::number)?;
        let output = shape::required(object, "output", at, shape::number)?;
        let cached = shape::optional(object, "cached", at, shape::number)?;
        Ok(Self {
            input,
            output,
            cached,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("input", Value::Number(self.input));
        object.insert("output", Value::Number(self.output));
        if let Some(held) = &self.cached {
            object.insert("cached", Value::Number(*held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepProducer {
    pub entry: String,
    pub label: String,
    pub kind: crate::shapes::provider::ProviderKindName,
    pub plan: Option<crate::shapes::provider::ProviderPlan>,
    pub model: String,
    pub host: Option<String>,
}

impl Shape for StepProducer {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let kind = shape::required(
            object,
            "kind",
            at,
            crate::shapes::provider::ProviderKindName::decode_at,
        )?;
        let plan = shape::optional(
            object,
            "plan",
            at,
            crate::shapes::provider::ProviderPlan::decode_at,
        )?;
        let model = shape::required(object, "model", at, shape::text)?;
        let host = shape::optional(object, "host", at, shape::text)?;
        Ok(Self {
            entry,
            label,
            kind,
            plan,
            model,
            host,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("label", Value::from(self.label.as_str()));
        object.insert("kind", self.kind.encode());
        if let Some(held) = &self.plan {
            object.insert("plan", held.encode());
        }
        object.insert("model", Value::from(self.model.as_str()));
        if let Some(held) = &self.host {
            object.insert("host", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CallEffect {
    Read(CallEffectRead),
    Written(CallEffectWritten),
    Resource(CallEffectResource),
    Held(CallEffectHeld),
}

impl Shape for CallEffect {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "read" => CallEffectRead::decode_at(value, at).map(Self::Read),
            "written" => CallEffectWritten::decode_at(value, at).map(Self::Written),
            "resource" => CallEffectResource::decode_at(value, at).map(Self::Resource),
            "held" => CallEffectHeld::decode_at(value, at).map(Self::Held),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Read(held) => held.encode(),
            Self::Written(held) => held.encode(),
            Self::Resource(held) => held.encode(),
            Self::Held(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallEffectRead {
    pub file: String,
    pub from: f64,
    pub to: f64,
    pub whole: Option<bool>,
    pub hash: Option<String>,
    pub scope: Option<String>,
}

impl Shape for CallEffectRead {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "read")
        })?;
        let file = shape::required(object, "file", at, shape::text)?;
        let from = shape::required(object, "from", at, shape::number)?;
        let to = shape::required(object, "to", at, shape::number)?;
        let whole = shape::optional(object, "whole", at, shape::flag)?;
        let hash = shape::optional(object, "hash", at, shape::text)?;
        let scope = shape::optional(object, "scope", at, shape::text)?;
        Ok(Self {
            file,
            from,
            to,
            whole,
            hash,
            scope,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("read"));
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("from", Value::Number(self.from));
        object.insert("to", Value::Number(self.to));
        if let Some(held) = &self.whole {
            object.insert("whole", Value::Bool(*held));
        }
        if let Some(held) = &self.hash {
            object.insert("hash", Value::from(held.as_str()));
        }
        if let Some(held) = &self.scope {
            object.insert("scope", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallEffectWritten {
    pub files: Vec<String>,
    pub views: Option<Vec<CallEffectWrittenViewsItem>>,
    pub scope: Option<String>,
}

impl Shape for CallEffectWritten {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "written")
        })?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let views = shape::optional(object, "views", at, |value, at| {
            shape::list(value, at, CallEffectWrittenViewsItem::decode_at)
        })?;
        let scope = shape::optional(object, "scope", at, shape::text)?;
        Ok(Self {
            files,
            views,
            scope,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("written"));
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if let Some(held) = &self.views {
            object.insert(
                "views",
                Value::Array(held.iter().map(|held| held.encode()).collect()),
            );
        }
        if let Some(held) = &self.scope {
            object.insert("scope", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallEffectResource {
    pub key: String,
}

impl Shape for CallEffectResource {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "resource")
        })?;
        let key = shape::required(object, "key", at, shape::text)?;
        Ok(Self { key })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("resource"));
        object.insert("key", Value::from(self.key.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallEffectHeld {
    pub file: String,
    pub tags: Vec<String>,
    pub scope: Option<String>,
}

impl Shape for CallEffectHeld {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "held")
        })?;
        let file = shape::required(object, "file", at, shape::text)?;
        let tags = shape::required(object, "tags", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let scope = shape::optional(object, "scope", at, shape::text)?;
        Ok(Self { file, tags, scope })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("held"));
        object.insert("file", Value::from(self.file.as_str()));
        object.insert(
            "tags",
            Value::Array(
                self.tags
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if let Some(held) = &self.scope {
            object.insert("scope", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallEffectWrittenViewsItem {
    pub file: String,
    pub hash: String,
    pub whole: bool,
}

impl Shape for CallEffectWrittenViewsItem {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, shape::text)?;
        let hash = shape::required(object, "hash", at, shape::text)?;
        let whole = shape::required(object, "whole", at, shape::flag)?;
        Ok(Self { file, hash, whole })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("hash", Value::from(self.hash.as_str()));
        object.insert("whole", Value::Bool(self.whole));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CallStatus {
    Ok,
    Refused,
    Failed,
    Cancelled,
    Unknown,
}

impl CallStatus {
    pub const ALL: [Self; 5] = [
        Self::Ok,
        Self::Refused,
        Self::Failed,
        Self::Cancelled,
        Self::Unknown,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Refused => "refused",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for CallStatus {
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
pub struct StoredCall {
    pub index: u64,
    pub wire_id: Option<String>,
    pub tool: String,
    pub arguments: String,
    pub input: Option<Value>,
    pub status: Option<CallStatus>,
    pub effect: Option<CallEffect>,
    pub output: Option<Value>,
    pub error: Option<StoredCallError>,
    pub result: Option<StoredCallResult>,
    pub slots: Option<Slots>,
}

impl Shape for StoredCall {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "call")
        })?;
        let index = shape::required(object, "index", at, shape::natural)?;
        let wire_id = shape::optional(object, "wireId", at, shape::text)?;
        let tool = shape::required(object, "tool", at, shape::text)?;
        let arguments = shape::required(object, "arguments", at, shape::text)?;
        let input = shape::optional(object, "input", at, shape::any)?;
        let status = shape::optional(object, "status", at, CallStatus::decode_at)?;
        let effect = shape::optional(object, "effect", at, CallEffect::decode_at)?;
        let output = shape::optional(object, "output", at, shape::any)?;
        let error = shape::optional(object, "error", at, StoredCallError::decode_at)?;
        let result = shape::optional(object, "result", at, StoredCallResult::decode_at)?;
        let slots = shape::optional(object, "slots", at, decode_slots)?;
        Ok(Self {
            index,
            wire_id,
            tool,
            arguments,
            input,
            status,
            effect,
            output,
            error,
            result,
            slots,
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
        if let Some(held) = &self.input {
            object.insert("input", held.clone());
        }
        if let Some(held) = &self.status {
            object.insert("status", held.encode());
        }
        if let Some(held) = &self.effect {
            object.insert("effect", held.encode());
        }
        if let Some(held) = &self.output {
            object.insert("output", held.clone());
        }
        if let Some(held) = &self.error {
            object.insert("error", held.encode());
        }
        if let Some(held) = &self.result {
            object.insert("result", held.encode());
        }
        if let Some(held) = &self.slots {
            object.insert("slots", encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoredCallError {
    pub code: String,
    pub message: String,
    pub fix: String,
}

impl Shape for StoredCallError {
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
pub struct StoredCallResult {
    pub text: String,
    pub is_error: bool,
}

impl Shape for StoredCallResult {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let is_error = shape::required(object, "isError", at, shape::flag)?;
        Ok(Self { text, is_error })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("text", Value::from(self.text.as_str()));
        object.insert("isError", Value::Bool(self.is_error));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepPart {
    Text(crate::shapes::step::TextPart),
    Thought(crate::shapes::step::ThoughtPart),
    Call(StoredCall),
}

impl Shape for StepPart {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "text" => crate::shapes::step::TextPart::decode_at(value, at).map(Self::Text),
            "thought" => crate::shapes::step::ThoughtPart::decode_at(value, at).map(Self::Thought),
            "call" => StoredCall::decode_at(value, at).map(Self::Call),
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
pub struct CoveredStep {
    pub run_id: String,
    pub step_id: String,
}

impl Shape for CoveredStep {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        Ok(Self { run_id, step_id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CoveredMessage {
    pub run_id: String,
    pub message_id: String,
}

impl Shape for CoveredMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let message_id = shape::required(object, "messageId", at, shape::text)?;
        Ok(Self { run_id, message_id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("messageId", Value::from(self.message_id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Coverage {
    pub runs: Vec<String>,
    pub steps: Vec<CoveredStep>,
    pub messages: Vec<CoveredMessage>,
    pub affected_runs: Vec<String>,
    pub elided: Vec<String>,
}

impl Shape for Coverage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let runs = shape::required(object, "runs", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let steps = shape::required(object, "steps", at, |value, at| {
            shape::list(value, at, CoveredStep::decode_at)
        })?;
        let messages = shape::required(object, "messages", at, |value, at| {
            shape::list(value, at, CoveredMessage::decode_at)
        })?;
        let affected_runs = shape::required(object, "affectedRuns", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let elided = shape::required(object, "elided", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self {
            runs,
            steps,
            messages,
            affected_runs,
            elided,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "runs",
            Value::Array(
                self.runs
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert(
            "steps",
            Value::Array(self.steps.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "messages",
            Value::Array(self.messages.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "affectedRuns",
            Value::Array(
                self.affected_runs
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert(
            "elided",
            Value::Array(
                self.elided
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunEnd {
    Done,
    Stopped,
    Failed,
    Parked,
    SchemaFailed,
    Lost,
}

impl RunEnd {
    pub const ALL: [Self; 6] = [
        Self::Done,
        Self::Stopped,
        Self::Failed,
        Self::Parked,
        Self::SchemaFailed,
        Self::Lost,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
            Self::Parked => "parked",
            Self::SchemaFailed => "schemaFailed",
            Self::Lost => "lost",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RunEnd {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TurnOutcome {
    Done,
    Stopped,
    Failed,
    Parked,
    SchemaFailed,
}

impl TurnOutcome {
    pub const ALL: [Self; 5] = [
        Self::Done,
        Self::Stopped,
        Self::Failed,
        Self::Parked,
        Self::SchemaFailed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
            Self::Parked => "parked",
            Self::SchemaFailed => "schemaFailed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for TurnOutcome {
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
pub struct ThreadRun {
    pub id: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub started_at: f64,
    pub live_at: Option<f64>,
    pub stop_requested_at: Option<f64>,
    pub settled_at: Option<f64>,
    pub end: Option<RunEnd>,
    pub from: Option<String>,
    pub slots: Option<Slots>,
}

impl Shape for ThreadRun {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let model = shape::optional(object, "model", at, shape::text)?;
        let effort = shape::optional(object, "effort", at, shape::text)?;
        let started_at = shape::required(object, "startedAt", at, shape::number)?;
        let live_at = shape::optional(object, "liveAt", at, shape::number)?;
        let stop_requested_at = shape::optional(object, "stopRequestedAt", at, shape::number)?;
        let settled_at = shape::optional(object, "settledAt", at, shape::number)?;
        let end = shape::optional(object, "end", at, RunEnd::decode_at)?;
        let from = shape::optional(object, "from", at, shape::text)?;
        let slots = shape::optional(object, "slots", at, decode_slots)?;
        Ok(Self {
            id,
            model,
            effort,
            started_at,
            live_at,
            stop_requested_at,
            settled_at,
            end,
            from,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.model {
            object.insert("model", Value::from(held.as_str()));
        }
        if let Some(held) = &self.effort {
            object.insert("effort", Value::from(held.as_str()));
        }
        object.insert("startedAt", Value::Number(self.started_at));
        if let Some(held) = &self.live_at {
            object.insert("liveAt", Value::Number(*held));
        }
        if let Some(held) = &self.stop_requested_at {
            object.insert("stopRequestedAt", Value::Number(*held));
        }
        if let Some(held) = &self.settled_at {
            object.insert("settledAt", Value::Number(*held));
        }
        if let Some(held) = &self.end {
            object.insert("end", held.encode());
        }
        if let Some(held) = &self.from {
            object.insert("from", Value::from(held.as_str()));
        }
        if let Some(held) = &self.slots {
            object.insert("slots", encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub text: String,
    pub files: Option<String>,
    pub note: Option<String>,
    pub starts_run: Option<bool>,
    pub taken: Option<MessageEntryTaken>,
    pub withdrawn: Option<()>,
    pub slots: Option<Slots>,
}

impl Shape for MessageEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "message")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let files = shape::optional(object, "files", at, shape::text)?;
        let note = shape::optional(object, "note", at, shape::text)?;
        let starts_run = shape::optional(object, "startsRun", at, shape::flag)?;
        let taken = shape::optional(object, "taken", at, MessageEntryTaken::decode_at)?;
        let withdrawn = shape::optional(object, "withdrawn", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let slots = shape::optional(object, "slots", at, decode_slots)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            text,
            files,
            note,
            starts_run,
            taken,
            withdrawn,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("message"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.files {
            object.insert("files", Value::from(held.as_str()));
        }
        if let Some(held) = &self.note {
            object.insert("note", Value::from(held.as_str()));
        }
        if let Some(held) = &self.starts_run {
            object.insert("startsRun", Value::Bool(*held));
        }
        if let Some(held) = &self.taken {
            object.insert("taken", held.encode());
        }
        if self.withdrawn.is_some() {
            object.insert("withdrawn", Value::Bool(true));
        }
        if let Some(held) = &self.slots {
            object.insert("slots", encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageEntryTaken {
    pub after: Option<String>,
}

impl Shape for MessageEntryTaken {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let after = shape::optional(object, "after", at, shape::text)?;
        Ok(Self { after })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepEntry {
    pub id: String,
    pub at: f64,
    pub run_id: String,
    pub producer: StepProducer,
    pub parts: Vec<StepPart>,
    pub finish: Option<String>,
    pub tokens: Option<StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
    pub generation: Option<String>,
    pub thoughts_retired: Option<()>,
}

impl Shape for StepEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "step")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let producer = shape::required(object, "producer", at, StepProducer::decode_at)?;
        let parts = shape::required(object, "parts", at, |value, at| {
            shape::list(value, at, StepPart::decode_at)
        })?;
        let finish = shape::optional(object, "finish", at, shape::text)?;
        let tokens = shape::optional(object, "tokens", at, StepTokens::decode_at)?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        let generation = shape::optional(object, "generation", at, shape::text)?;
        let thoughts_retired = shape::optional(object, "thoughtsRetired", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            producer,
            parts,
            finish,
            tokens,
            cost,
            generation,
            thoughts_retired,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("step"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("producer", self.producer.encode());
        object.insert(
            "parts",
            Value::Array(self.parts.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.finish {
            object.insert("finish", Value::from(held.as_str()));
        }
        if let Some(held) = &self.tokens {
            object.insert("tokens", held.encode());
        }
        if let Some(held) = &self.cost {
            object.insert("cost", held.encode());
        }
        if let Some(held) = &self.generation {
            object.insert("generation", Value::from(held.as_str()));
        }
        if self.thoughts_retired.is_some() {
            object.insert("thoughtsRetired", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UsageEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub tokens: Option<StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
    pub model: Option<String>,
    pub finish: Option<String>,
    pub provider: Option<String>,
    pub generation: Option<String>,
    pub purpose: Option<UsageEntryPurpose>,
}

impl Shape for UsageEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "usage")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let tokens = shape::optional(object, "tokens", at, StepTokens::decode_at)?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        let model = shape::optional(object, "model", at, shape::text)?;
        let finish = shape::optional(object, "finish", at, shape::text)?;
        let provider = shape::optional(object, "provider", at, shape::text)?;
        let generation = shape::optional(object, "generation", at, shape::text)?;
        let purpose = shape::optional(object, "purpose", at, UsageEntryPurpose::decode_at)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            tokens,
            cost,
            model,
            finish,
            provider,
            generation,
            purpose,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("usage"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        if let Some(held) = &self.tokens {
            object.insert("tokens", held.encode());
        }
        if let Some(held) = &self.cost {
            object.insert("cost", held.encode());
        }
        if let Some(held) = &self.model {
            object.insert("model", Value::from(held.as_str()));
        }
        if let Some(held) = &self.finish {
            object.insert("finish", Value::from(held.as_str()));
        }
        if let Some(held) = &self.provider {
            object.insert("provider", Value::from(held.as_str()));
        }
        if let Some(held) = &self.generation {
            object.insert("generation", Value::from(held.as_str()));
        }
        if let Some(held) = &self.purpose {
            object.insert("purpose", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UsageEntryPurpose {
    Title,
    Failed,
    Summary,
}

impl UsageEntryPurpose {
    pub const ALL: [Self; 3] = [Self::Title, Self::Failed, Self::Summary];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Failed => "failed",
            Self::Summary => "summary",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for UsageEntryPurpose {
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
pub struct TurnEndEntry {
    pub id: String,
    pub at: f64,
    pub run_id: String,
    pub outcome: TurnOutcome,
    pub answer: Option<Value>,
    pub question: Option<String>,
    pub issues: Option<Vec<String>>,
    pub last: Option<String>,
}

impl Shape for TurnEndEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "turnEnd")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let outcome = shape::required(object, "outcome", at, TurnOutcome::decode_at)?;
        let answer = shape::optional(object, "answer", at, shape::any)?;
        let question = shape::optional(object, "question", at, shape::text)?;
        let issues = shape::optional(object, "issues", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let last = shape::optional(object, "last", at, shape::text)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            outcome,
            answer,
            question,
            issues,
            last,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("turnEnd"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("outcome", self.outcome.encode());
        if let Some(held) = &self.answer {
            object.insert("answer", held.clone());
        }
        if let Some(held) = &self.question {
            object.insert("question", Value::from(held.as_str()));
        }
        if let Some(held) = &self.issues {
            object.insert(
                "issues",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if let Some(held) = &self.last {
            object.insert("last", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NoticeEntry {
    pub id: String,
    pub at: f64,
    pub run_id: String,
    pub notice: crate::shapes::health::Notice,
}

impl Shape for NoticeEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "notice")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let notice = shape::required(
            object,
            "notice",
            at,
            crate::shapes::health::Notice::decode_at,
        )?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            notice,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("notice"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("notice", self.notice.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkippedEntry {
    pub id: String,
    pub at: f64,
    pub run_id: String,
    pub step_id: Option<String>,
    pub entry: String,
    pub label: String,
    pub reason: crate::shapes::provider::SkipReason,
}

impl Shape for SkippedEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "skipped")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::optional(object, "stepId", at, shape::text)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let reason = shape::required(
            object,
            "reason",
            at,
            crate::shapes::provider::SkipReason::decode_at,
        )?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            step_id,
            entry,
            label,
            reason,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("skipped"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("runId", Value::from(self.run_id.as_str()));
        if let Some(held) = &self.step_id {
            object.insert("stepId", Value::from(held.as_str()));
        }
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("label", Value::from(self.label.as_str()));
        object.insert("reason", self.reason.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SummaryEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub text: String,
    pub covers: Coverage,
    pub after: Option<String>,
    pub tokens: Option<StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
}

impl Shape for SummaryEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "summary")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let covers = shape::required(object, "covers", at, Coverage::decode_at)?;
        let after = shape::optional(object, "after", at, shape::text)?;
        let tokens = shape::optional(object, "tokens", at, StepTokens::decode_at)?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            text,
            covers,
            after,
            tokens,
            cost,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("summary"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("text", Value::from(self.text.as_str()));
        object.insert("covers", self.covers.encode());
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        if let Some(held) = &self.tokens {
            object.insert("tokens", held.encode());
        }
        if let Some(held) = &self.cost {
            object.insert("cost", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RotationEntry {
    pub id: String,
    pub at: f64,
    pub run_id: String,
    pub covers: Coverage,
    pub after: Option<String>,
}

impl Shape for RotationEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "rotation")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let covers = shape::required(object, "covers", at, Coverage::decode_at)?;
        let after = shape::optional(object, "after", at, shape::text)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            covers,
            after,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("rotation"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("covers", self.covers.encode());
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RestoredReadEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub summary: String,
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
    pub text: String,
    pub is_error: bool,
    pub effect: Option<CallEffect>,
}

impl Shape for RestoredReadEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "restoredRead")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let summary = shape::required(object, "summary", at, shape::text)?;
        let call_id = shape::required(object, "callId", at, shape::text)?;
        let tool = shape::required(object, "tool", at, shape::text)?;
        let arguments = shape::required(object, "arguments", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let is_error = shape::required(object, "isError", at, shape::flag)?;
        let effect = shape::optional(object, "effect", at, CallEffect::decode_at)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            summary,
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
        object.insert("kind", Value::from("restoredRead"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("summary", Value::from(self.summary.as_str()));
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
pub struct RewindEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub entry: String,
    pub runs: Vec<String>,
    pub slots: Option<Slots>,
}

impl Shape for RewindEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "rewind")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let runs = shape::required(object, "runs", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let slots = shape::optional(object, "slots", at, decode_slots)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            entry,
            runs,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("rewind"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert(
            "runs",
            Value::Array(
                self.runs
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if let Some(held) = &self.slots {
            object.insert("slots", encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RedoEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub rewind: String,
}

impl Shape for RedoEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "redo")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let rewind = shape::required(object, "rewind", at, shape::text)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            rewind,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("redo"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("rewind", Value::from(self.rewind.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CutSummary {
    pub text: String,
    pub tokens: Option<StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
}

impl Shape for CutSummary {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let tokens = shape::optional(object, "tokens", at, StepTokens::decode_at)?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        Ok(Self { text, tokens, cost })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.tokens {
            object.insert("tokens", held.encode());
        }
        if let Some(held) = &self.cost {
            object.insert("cost", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CutEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub mode: CutEntryMode,
    pub through: String,
    pub summary: Option<CutSummary>,
}

impl Shape for CutEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "cut")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let mode = shape::required(object, "mode", at, CutEntryMode::decode_at)?;
        let through = shape::required(object, "through", at, shape::text)?;
        let summary = shape::optional(object, "summary", at, CutSummary::decode_at)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            mode,
            through,
            summary,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("cut"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("mode", self.mode.encode());
        object.insert("through", Value::from(self.through.as_str()));
        if let Some(held) = &self.summary {
            object.insert("summary", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CutEntryMode {
    Clear,
    Compact,
}

impl CutEntryMode {
    pub const ALL: [Self; 2] = [Self::Clear, Self::Compact];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Compact => "compact",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for CutEntryMode {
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
pub struct UncutEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub cut: String,
}

impl Shape for UncutEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "uncut")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let cut = shape::required(object, "cut", at, shape::text)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            cut,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("uncut"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("cut", Value::from(self.cut.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CustomEntry {
    pub id: String,
    pub at: f64,
    pub run_id: Option<String>,
    pub owner: String,
    pub payload: Value,
}

impl Shape for CustomEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "custom")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let owner = shape::required(object, "owner", at, shape::text)?;
        let payload = shape::required(object, "payload", at, shape::any)?;
        Ok(Self {
            id,
            at: at_field,
            run_id,
            owner,
            payload,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("custom"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("owner", Value::from(self.owner.as_str()));
        object.insert("payload", self.payload.clone());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DamagedEntry {
    pub value: Record<Value>,
}

impl Shape for DamagedEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "damaged")
        })?;
        let value_field = shape::required(object, "value", at, |value, at| {
            shape::record(value, at, shape::any)
        })?;
        Ok(Self { value: value_field })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("damaged"));
        object.insert(
            "value",
            shape::record_value(&self.value, |held| held.clone()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum KnownEntry {
    Message(MessageEntry),
    Step(StepEntry),
    Usage(UsageEntry),
    TurnEnd(TurnEndEntry),
    Notice(NoticeEntry),
    Skipped(SkippedEntry),
    Summary(SummaryEntry),
    Rotation(RotationEntry),
    RestoredRead(RestoredReadEntry),
    Rewind(RewindEntry),
    Redo(RedoEntry),
    Cut(CutEntry),
    Uncut(UncutEntry),
    Custom(CustomEntry),
    Damaged(DamagedEntry),
}

impl Shape for KnownEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "message" => MessageEntry::decode_at(value, at).map(Self::Message),
            "step" => StepEntry::decode_at(value, at).map(Self::Step),
            "usage" => UsageEntry::decode_at(value, at).map(Self::Usage),
            "turnEnd" => TurnEndEntry::decode_at(value, at).map(Self::TurnEnd),
            "notice" => NoticeEntry::decode_at(value, at).map(Self::Notice),
            "skipped" => SkippedEntry::decode_at(value, at).map(Self::Skipped),
            "summary" => SummaryEntry::decode_at(value, at).map(Self::Summary),
            "rotation" => RotationEntry::decode_at(value, at).map(Self::Rotation),
            "restoredRead" => RestoredReadEntry::decode_at(value, at).map(Self::RestoredRead),
            "rewind" => RewindEntry::decode_at(value, at).map(Self::Rewind),
            "redo" => RedoEntry::decode_at(value, at).map(Self::Redo),
            "cut" => CutEntry::decode_at(value, at).map(Self::Cut),
            "uncut" => UncutEntry::decode_at(value, at).map(Self::Uncut),
            "custom" => CustomEntry::decode_at(value, at).map(Self::Custom),
            "damaged" => DamagedEntry::decode_at(value, at).map(Self::Damaged),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Message(held) => held.encode(),
            Self::Step(held) => held.encode(),
            Self::Usage(held) => held.encode(),
            Self::TurnEnd(held) => held.encode(),
            Self::Notice(held) => held.encode(),
            Self::Skipped(held) => held.encode(),
            Self::Summary(held) => held.encode(),
            Self::Rotation(held) => held.encode(),
            Self::RestoredRead(held) => held.encode(),
            Self::Rewind(held) => held.encode(),
            Self::Redo(held) => held.encode(),
            Self::Cut(held) => held.encode(),
            Self::Uncut(held) => held.encode(),
            Self::Custom(held) => held.encode(),
            Self::Damaged(held) => held.encode(),
        }
    }
}

pub type RawEntry = Record<Value>;

pub fn decode_raw_entry(value: &Value, at: &mut Path) -> Result<RawEntry, Refused> {
    shape::record(value, at, shape::any)
}

pub fn encode_raw_entry(held: &RawEntry) -> Value {
    shape::record_value(held, |held| held.clone())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    KnownEntry(KnownEntry),
    RawEntry(RawEntry),
}

impl Entry {
    fn decode_plain(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = KnownEntry::decode_at(value, at) {
            return Ok(Self::KnownEntry(held));
        }
        if let Ok(held) = decode_raw_entry(value, at) {
            return Ok(Self::RawEntry(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }
}

impl Shape for Entry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        {
            let value = &hooks::entry_form(value);
            Self::decode_plain(value, at)
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::KnownEntry(held) => held.encode(),
            Self::RawEntry(held) => encode_raw_entry(held),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub id: String,
    pub title: String,
    pub titled_by: Option<ThreadTitledBy>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub created_at: f64,
    pub last_activity: f64,
    pub branched_from: Option<ThreadBranchedFrom>,
    pub converted_from: Option<crate::shapes::handoff::HandoffSource>,
    pub runs: Vec<ThreadRun>,
    pub entries: Vec<Entry>,
    pub slots: Option<Slots>,
}

impl Shape for Thread {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "version", at, |value, at| {
            shape::is_number(value, at, 1.0)
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let title = shape::required(object, "title", at, shape::text)?;
        let titled_by = shape::optional(object, "titledBy", at, ThreadTitledBy::decode_at)?;
        let model = shape::optional(object, "model", at, shape::text)?;
        let effort = shape::optional(object, "effort", at, shape::text)?;
        let created_at = shape::required(object, "createdAt", at, shape::number)?;
        let last_activity = shape::required(object, "lastActivity", at, shape::number)?;
        let branched_from =
            shape::optional(object, "branchedFrom", at, ThreadBranchedFrom::decode_at)?;
        let converted_from = shape::optional(
            object,
            "convertedFrom",
            at,
            crate::shapes::handoff::HandoffSource::decode_at,
        )?;
        let runs = shape::required(object, "runs", at, |value, at| {
            shape::list(value, at, ThreadRun::decode_at)
        })?;
        let entries = shape::required(object, "entries", at, |value, at| {
            shape::list(value, at, Entry::decode_at)
        })?;
        let slots = shape::optional(object, "slots", at, decode_slots)?;
        Ok(Self {
            id,
            title,
            titled_by,
            model,
            effort,
            created_at,
            last_activity,
            branched_from,
            converted_from,
            runs,
            entries,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("version", Value::Number(1.0));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("title", Value::from(self.title.as_str()));
        if let Some(held) = &self.titled_by {
            object.insert("titledBy", held.encode());
        }
        if let Some(held) = &self.model {
            object.insert("model", Value::from(held.as_str()));
        }
        if let Some(held) = &self.effort {
            object.insert("effort", Value::from(held.as_str()));
        }
        object.insert("createdAt", Value::Number(self.created_at));
        object.insert("lastActivity", Value::Number(self.last_activity));
        if let Some(held) = &self.branched_from {
            object.insert("branchedFrom", held.encode());
        }
        if let Some(held) = &self.converted_from {
            object.insert("convertedFrom", held.encode());
        }
        object.insert(
            "runs",
            Value::Array(self.runs.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "entries",
            Value::Array(self.entries.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.slots {
            object.insert("slots", encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreadTitledBy {
    Person,
    Model,
}

impl ThreadTitledBy {
    pub const ALL: [Self; 2] = [Self::Person, Self::Model];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Model => "model",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ThreadTitledBy {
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
pub struct ThreadBranchedFrom {
    pub thread: String,
    pub entry: String,
    pub root: String,
}

impl Shape for ThreadBranchedFrom {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let thread = shape::required(object, "thread", at, shape::text)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let root = shape::required(object, "root", at, shape::text)?;
        Ok(Self {
            thread,
            entry,
            root,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("thread", Value::from(self.thread.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("root", Value::from(self.root.as_str()));
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "Slots" => decode_slots(value, at).map(|held| encode_slots(&held)),
        "StepTokens" => StepTokens::decode_at(value, at).map(|held| held.encode()),
        "StepProducer" => StepProducer::decode_at(value, at).map(|held| held.encode()),
        "CallEffect" => CallEffect::decode_at(value, at).map(|held| held.encode()),
        "CallStatus" => CallStatus::decode_at(value, at).map(|held| held.encode()),
        "StoredCall" => StoredCall::decode_at(value, at).map(|held| held.encode()),
        "StepPart" => StepPart::decode_at(value, at).map(|held| held.encode()),
        "CoveredStep" => CoveredStep::decode_at(value, at).map(|held| held.encode()),
        "CoveredMessage" => CoveredMessage::decode_at(value, at).map(|held| held.encode()),
        "Coverage" => Coverage::decode_at(value, at).map(|held| held.encode()),
        "RunEnd" => RunEnd::decode_at(value, at).map(|held| held.encode()),
        "TurnOutcome" => TurnOutcome::decode_at(value, at).map(|held| held.encode()),
        "ThreadRun" => ThreadRun::decode_at(value, at).map(|held| held.encode()),
        "MessageEntry" => MessageEntry::decode_at(value, at).map(|held| held.encode()),
        "StepEntry" => StepEntry::decode_at(value, at).map(|held| held.encode()),
        "UsageEntry" => UsageEntry::decode_at(value, at).map(|held| held.encode()),
        "TurnEndEntry" => TurnEndEntry::decode_at(value, at).map(|held| held.encode()),
        "NoticeEntry" => NoticeEntry::decode_at(value, at).map(|held| held.encode()),
        "SkippedEntry" => SkippedEntry::decode_at(value, at).map(|held| held.encode()),
        "SummaryEntry" => SummaryEntry::decode_at(value, at).map(|held| held.encode()),
        "RotationEntry" => RotationEntry::decode_at(value, at).map(|held| held.encode()),
        "RestoredReadEntry" => RestoredReadEntry::decode_at(value, at).map(|held| held.encode()),
        "RewindEntry" => RewindEntry::decode_at(value, at).map(|held| held.encode()),
        "RedoEntry" => RedoEntry::decode_at(value, at).map(|held| held.encode()),
        "CutSummary" => CutSummary::decode_at(value, at).map(|held| held.encode()),
        "CutEntry" => CutEntry::decode_at(value, at).map(|held| held.encode()),
        "UncutEntry" => UncutEntry::decode_at(value, at).map(|held| held.encode()),
        "CustomEntry" => CustomEntry::decode_at(value, at).map(|held| held.encode()),
        "DamagedEntry" => DamagedEntry::decode_at(value, at).map(|held| held.encode()),
        "KnownEntry" => KnownEntry::decode_at(value, at).map(|held| held.encode()),
        "RawEntry" => decode_raw_entry(value, at).map(|held| encode_raw_entry(&held)),
        "Entry" => Entry::decode_at(value, at).map(|held| held.encode()),
        "Thread" => Thread::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
