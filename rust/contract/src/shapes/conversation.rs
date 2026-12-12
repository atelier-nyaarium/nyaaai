//! Generated from schema/conversation.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Record, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct ToolListing {
    pub name: String,
    pub description: String,
    pub input_schema: Record<Value>,
    pub concurrent: Option<()>,
    pub parks: Option<()>,
    pub restores: Option<()>,
    pub pinned: Option<()>,
    pub searches: Option<()>,
    pub reloads: Option<()>,
}

impl Shape for ToolListing {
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
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PromptSection {
    pub title: String,
    pub body: String,
}

impl Shape for PromptSection {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let title = shape::required(object, "title", at, shape::text)?;
        let body = shape::required(object, "body", at, shape::text)?;
        Ok(Self { title, body })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("title", Value::from(self.title.as_str()));
        object.insert("body", Value::from(self.body.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentMode {
    pub name: String,
    pub lines: Vec<String>,
    pub kept: Vec<crate::shapes::reminder::PinnedItem>,
}

impl Shape for AgentMode {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let lines = shape::required(object, "lines", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let kept = shape::required(object, "kept", at, |value, at| {
            shape::list(value, at, crate::shapes::reminder::PinnedItem::decode_at)
        })?;
        Ok(Self { name, lines, kept })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        object.insert(
            "lines",
            Value::Array(
                self.lines
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert(
            "kept",
            Value::Array(self.kept.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConversationOptions {
    pub use_: crate::shapes::model::ModelUse,
    pub tag: crate::shapes::usage::CallTag,
    pub sections: Option<Vec<PromptSection>>,
    pub rules: Vec<PromptSection>,
    pub pinned: Option<Vec<crate::shapes::reminder::PinnedItem>>,
    pub reminders: Option<()>,
    pub mode: Option<AgentMode>,
    pub tools: Vec<ToolListing>,
    pub step_cap: Option<u64>,
    pub uncached: Option<()>,
}

impl Shape for ConversationOptions {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let use_ = shape::required(object, "use", at, crate::shapes::model::ModelUse::decode_at)?;
        let tag = shape::required(object, "tag", at, crate::shapes::usage::CallTag::decode_at)?;
        let sections = shape::optional(object, "sections", at, |value, at| {
            shape::list(value, at, PromptSection::decode_at)
        })?;
        let rules = shape::required(object, "rules", at, |value, at| {
            shape::list(value, at, PromptSection::decode_at)
        })?;
        let pinned = shape::optional(object, "pinned", at, |value, at| {
            shape::list(value, at, crate::shapes::reminder::PinnedItem::decode_at)
        })?;
        let reminders = shape::optional(object, "reminders", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let mode = shape::optional(object, "mode", at, AgentMode::decode_at)?;
        let tools = shape::required(object, "tools", at, |value, at| {
            shape::list(value, at, ToolListing::decode_at)
        })?;
        let step_cap = shape::optional(object, "stepCap", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let uncached = shape::optional(object, "uncached", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            use_,
            tag,
            sections,
            rules,
            pinned,
            reminders,
            mode,
            tools,
            step_cap,
            uncached,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("use", self.use_.encode());
        object.insert("tag", self.tag.encode());
        if let Some(held) = &self.sections {
            object.insert(
                "sections",
                Value::Array(held.iter().map(|held| held.encode()).collect()),
            );
        }
        object.insert(
            "rules",
            Value::Array(self.rules.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.pinned {
            object.insert(
                "pinned",
                Value::Array(held.iter().map(|held| held.encode()).collect()),
            );
        }
        if self.reminders.is_some() {
            object.insert("reminders", Value::Bool(true));
        }
        if let Some(held) = &self.mode {
            object.insert("mode", held.encode());
        }
        object.insert(
            "tools",
            Value::Array(self.tools.iter().map(|held| held.encode()).collect()),
        );
        if let Some(held) = &self.step_cap {
            object.insert("stepCap", Value::Number(*held as f64));
        }
        if self.uncached.is_some() {
            object.insert("uncached", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnswerSpec {
    pub name: String,
    pub schema: Record<Value>,
}

impl Shape for AnswerSpec {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let schema = shape::required(object, "schema", at, |value, at| {
            shape::record(value, at, shape::any)
        })?;
        Ok(Self { name, schema })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        object.insert(
            "schema",
            shape::record_value(&self.schema, |held| held.clone()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageInput {
    pub id: Option<String>,
    pub text: String,
    pub files: Option<String>,
    pub reminders: Option<Vec<crate::shapes::reminder::StoredReminder>>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for MessageInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::optional(object, "id", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let files = shape::optional(object, "files", at, shape::text)?;
        let reminders = shape::optional(object, "reminders", at, |value, at| {
            shape::list(
                value,
                at,
                crate::shapes::reminder::StoredReminder::decode_at,
            )
        })?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            id,
            text,
            files,
            reminders,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.id {
            object.insert("id", Value::from(held.as_str()));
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
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub run_id: String,
    pub step_id: String,
    pub index: u64,
    pub tool: String,
    pub input: Value,
    pub restores: Option<()>,
    pub room: Option<u64>,
    pub shape: Option<String>,
}

impl Shape for ToolCall {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let index = shape::required(object, "index", at, shape::natural)?;
        let tool = shape::required(object, "tool", at, shape::text)?;
        let input = shape::required(object, "input", at, shape::any)?;
        let restores = shape::optional(object, "restores", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let room = shape::optional(object, "room", at, shape::natural)?;
        let shape_field = shape::optional(object, "shape", at, shape::text)?;
        Ok(Self {
            id,
            run_id,
            step_id,
            index,
            tool,
            input,
            restores,
            room,
            shape: shape_field,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("index", Value::Number(self.index as f64));
        object.insert("tool", Value::from(self.tool.as_str()));
        object.insert("input", self.input.clone());
        if self.restores.is_some() {
            object.insert("restores", Value::Bool(true));
        }
        if let Some(held) = &self.room {
            object.insert("room", Value::Number(*held as f64));
        }
        if let Some(held) = &self.shape {
            object.insert("shape", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolAnswer {
    pub status: crate::shapes::thread::CallStatus,
    pub effect: Option<crate::shapes::thread::CallEffect>,
    pub error: Option<ToolAnswerError>,
    pub result: ToolAnswerResult,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ToolAnswer {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let status = shape::required(
            object,
            "status",
            at,
            crate::shapes::thread::CallStatus::decode_at,
        )?;
        let effect = shape::optional(
            object,
            "effect",
            at,
            crate::shapes::thread::CallEffect::decode_at,
        )?;
        let error = shape::optional(object, "error", at, ToolAnswerError::decode_at)?;
        let result = shape::required(object, "result", at, ToolAnswerResult::decode_at)?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            status,
            effect,
            error,
            result,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("status", self.status.encode());
        if let Some(held) = &self.effect {
            object.insert("effect", held.encode());
        }
        if let Some(held) = &self.error {
            object.insert("error", held.encode());
        }
        object.insert("result", self.result.encode());
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolAnswerError {
    pub code: String,
    pub message: String,
    pub fix: String,
}

impl Shape for ToolAnswerError {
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
pub struct ToolAnswerResult {
    pub text: String,
    pub is_error: bool,
}

impl Shape for ToolAnswerResult {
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
pub struct CompactionModel {
    pub model: String,
    pub effort: Option<crate::shapes::step::Effort>,
}

impl Shape for CompactionModel {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let model = shape::required(object, "model", at, shape::text)?;
        let effort = shape::optional(object, "effort", at, crate::shapes::step::Effort::decode_at)?;
        Ok(Self { model, effort })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("model", Value::from(self.model.as_str()));
        if let Some(held) = &self.effort {
            object.insert("effort", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostRequest {
    Event(HostRequestEvent),
    State(HostRequestState),
    Tool(HostRequestTool),
    Seen(HostRequestSeen),
    Compactor(HostRequestCompactor),
}

impl HostRequest {
    pub const TAGS: &[&str] = &["event", "state", "tool", "seen", "compactor"];
}

impl Shape for HostRequest {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "event" => HostRequestEvent::decode_at(value, at).map(Self::Event),
            "state" => HostRequestState::decode_at(value, at).map(Self::State),
            "tool" => HostRequestTool::decode_at(value, at).map(Self::Tool),
            "seen" => HostRequestSeen::decode_at(value, at).map(Self::Seen),
            "compactor" => HostRequestCompactor::decode_at(value, at).map(Self::Compactor),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Event(held) => held.encode(),
            Self::State(held) => held.encode(),
            Self::Tool(held) => held.encode(),
            Self::Seen(held) => held.encode(),
            Self::Compactor(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestEvent {
    pub event: crate::shapes::thread_event::ThreadEvent,
}

impl Shape for HostRequestEvent {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "event")
        })?;
        let event = shape::required(
            object,
            "event",
            at,
            crate::shapes::thread_event::ThreadEvent::decode_at,
        )?;
        Ok(Self { event })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("event"));
        object.insert("event", self.event.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestState {
    pub run_id: String,
}

impl Shape for HostRequestState {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "state")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        Ok(Self { run_id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("state"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestTool {
    pub call: ToolCall,
}

impl Shape for HostRequestTool {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "tool")
        })?;
        let call = shape::required(object, "call", at, ToolCall::decode_at)?;
        Ok(Self { call })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("tool"));
        object.insert("call", self.call.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestSeen {
    pub run_id: String,
    pub files: Vec<crate::shapes::history::VisibleFile>,
}

impl Shape for HostRequestSeen {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "seen")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, crate::shapes::history::VisibleFile::decode_at)
        })?;
        Ok(Self { run_id, files })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("seen"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert(
            "files",
            Value::Array(self.files.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostRequestCompactor {}

impl Shape for HostRequestCompactor {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "compactor")
        })?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("compactor"));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LiveFrame {
    StepStarted(LiveFrameStepStarted),
    StepSnapshot(LiveFrameStepSnapshot),
    AttemptReset(LiveFrameAttemptReset),
    Retry(LiveFrameRetry),
    Held(LiveFrameHeld),
    Released(LiveFrameReleased),
    ToolCancelled(LiveFrameToolCancelled),
}

impl LiveFrame {
    pub const TAGS: &[&str] = &[
        "stepStarted",
        "stepSnapshot",
        "attemptReset",
        "retry",
        "held",
        "released",
        "toolCancelled",
    ];
}

impl Shape for LiveFrame {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "stepStarted" => LiveFrameStepStarted::decode_at(value, at).map(Self::StepStarted),
            "stepSnapshot" => LiveFrameStepSnapshot::decode_at(value, at).map(Self::StepSnapshot),
            "attemptReset" => LiveFrameAttemptReset::decode_at(value, at).map(Self::AttemptReset),
            "retry" => LiveFrameRetry::decode_at(value, at).map(Self::Retry),
            "held" => LiveFrameHeld::decode_at(value, at).map(Self::Held),
            "released" => LiveFrameReleased::decode_at(value, at).map(Self::Released),
            "toolCancelled" => {
                LiveFrameToolCancelled::decode_at(value, at).map(Self::ToolCancelled)
            }
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::StepStarted(held) => held.encode(),
            Self::StepSnapshot(held) => held.encode(),
            Self::AttemptReset(held) => held.encode(),
            Self::Retry(held) => held.encode(),
            Self::Held(held) => held.encode(),
            Self::Released(held) => held.encode(),
            Self::ToolCancelled(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameStepStarted {
    pub run_id: String,
    pub step_id: String,
    pub model: String,
}

impl Shape for LiveFrameStepStarted {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "stepStarted")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self {
            run_id,
            step_id,
            model,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("stepStarted"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameStepSnapshot {
    pub run_id: String,
    pub step_id: String,
    pub attempt: u64,
    pub producer: crate::shapes::thread::StepProducer,
    pub parts: Vec<crate::shapes::thread::StepPart>,
}

impl Shape for LiveFrameStepSnapshot {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "stepSnapshot")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let attempt = shape::required(object, "attempt", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let producer = shape::required(
            object,
            "producer",
            at,
            crate::shapes::thread::StepProducer::decode_at,
        )?;
        let parts = shape::required(object, "parts", at, |value, at| {
            shape::list(value, at, crate::shapes::thread::StepPart::decode_at)
        })?;
        Ok(Self {
            run_id,
            step_id,
            attempt,
            producer,
            parts,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("stepSnapshot"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("attempt", Value::Number(self.attempt as f64));
        object.insert("producer", self.producer.encode());
        object.insert(
            "parts",
            Value::Array(self.parts.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameAttemptReset {
    pub run_id: String,
    pub step_id: String,
    pub attempt: u64,
}

impl Shape for LiveFrameAttemptReset {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "attemptReset")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let attempt = shape::required(object, "attempt", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        Ok(Self {
            run_id,
            step_id,
            attempt,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("attemptReset"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("attempt", Value::Number(self.attempt as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameRetry {
    pub run_id: String,
    pub attempt: u64,
    pub wait_ms: f64,
    pub status: crate::shapes::health::ErrorStatus,
}

impl Shape for LiveFrameRetry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "retry")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let attempt = shape::required(object, "attempt", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let wait_ms = shape::required(object, "waitMs", at, shape::number)?;
        let status = shape::required(
            object,
            "status",
            at,
            crate::shapes::health::ErrorStatus::decode_at,
        )?;
        Ok(Self {
            run_id,
            attempt,
            wait_ms,
            status,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("retry"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("attempt", Value::Number(self.attempt as f64));
        object.insert("waitMs", Value::Number(self.wait_ms));
        object.insert("status", self.status.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameHeld {
    pub run_id: String,
    pub waiting: crate::shapes::health::GateWaiting,
}

impl Shape for LiveFrameHeld {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "held")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let waiting = shape::required(
            object,
            "waiting",
            at,
            crate::shapes::health::GateWaiting::decode_at,
        )?;
        Ok(Self { run_id, waiting })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("held"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("waiting", self.waiting.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameReleased {
    pub run_id: String,
}

impl Shape for LiveFrameReleased {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "released")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        Ok(Self { run_id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("released"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveFrameToolCancelled {
    pub id: String,
}

impl Shape for LiveFrameToolCancelled {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "toolCancelled")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("toolCancelled"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopReason {
    Person,
    Deadline,
    StepCap,
}

impl StopReason {
    pub const ALL: [Self; 3] = [Self::Person, Self::Deadline, Self::StepCap];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Deadline => "deadline",
            Self::StepCap => "stepCap",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for StopReason {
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
pub struct TurnResult {
    pub run_id: String,
    pub outcome: crate::shapes::thread::TurnOutcome,
    pub finish: Option<String>,
    pub stopped: Option<StopReason>,
    pub answer: Option<Value>,
    pub question: Option<String>,
    pub issues: Option<Vec<String>>,
    pub last: Option<String>,
}

impl Shape for TurnResult {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let outcome = shape::required(
            object,
            "outcome",
            at,
            crate::shapes::thread::TurnOutcome::decode_at,
        )?;
        let finish = shape::optional(object, "finish", at, shape::text)?;
        let stopped = shape::optional(object, "stopped", at, StopReason::decode_at)?;
        let answer = shape::optional(object, "answer", at, shape::any)?;
        let question = shape::optional(object, "question", at, shape::text)?;
        let issues = shape::optional(object, "issues", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let last = shape::optional(object, "last", at, shape::text)?;
        Ok(Self {
            run_id,
            outcome,
            finish,
            stopped,
            answer,
            question,
            issues,
            last,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("outcome", self.outcome.encode());
        if let Some(held) = &self.finish {
            object.insert("finish", Value::from(held.as_str()));
        }
        if let Some(held) = &self.stopped {
            object.insert("stopped", held.encode());
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConversationRefusal {
    Busy,
    NoRun,
    Taken,
    Nothing,
    NoModel,
    Stopped,
    Failed,
}

impl ConversationRefusal {
    pub const ALL: [Self; 7] = [
        Self::Busy,
        Self::NoRun,
        Self::Taken,
        Self::Nothing,
        Self::NoModel,
        Self::Stopped,
        Self::Failed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::NoRun => "noRun",
            Self::Taken => "taken",
            Self::Nothing => "nothing",
            Self::NoModel => "noModel",
            Self::Stopped => "stopped",
            Self::Failed => "failed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ConversationRefusal {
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

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "ToolListing" => ToolListing::decode_at(value, at).map(|held| held.encode()),
        "PromptSection" => PromptSection::decode_at(value, at).map(|held| held.encode()),
        "AgentMode" => AgentMode::decode_at(value, at).map(|held| held.encode()),
        "ConversationOptions" => {
            ConversationOptions::decode_at(value, at).map(|held| held.encode())
        }
        "AnswerSpec" => AnswerSpec::decode_at(value, at).map(|held| held.encode()),
        "MessageInput" => MessageInput::decode_at(value, at).map(|held| held.encode()),
        "ToolCall" => ToolCall::decode_at(value, at).map(|held| held.encode()),
        "ToolAnswer" => ToolAnswer::decode_at(value, at).map(|held| held.encode()),
        "CompactionModel" => CompactionModel::decode_at(value, at).map(|held| held.encode()),
        "HostRequest" => HostRequest::decode_at(value, at).map(|held| held.encode()),
        "LiveFrame" => LiveFrame::decode_at(value, at).map(|held| held.encode()),
        "StopReason" => StopReason::decode_at(value, at).map(|held| held.encode()),
        "TurnResult" => TurnResult::decode_at(value, at).map(|held| held.encode()),
        "ConversationRefusal" => {
            ConversationRefusal::decode_at(value, at).map(|held| held.encode())
        }
        _ => return None,
    })
}
