//! Generated from schema/threadEvent.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct RestoredRead {
    pub id: String,
    pub call_id: String,
    pub tool: String,
    pub arguments: String,
    pub text: String,
    pub is_error: bool,
    pub effect: Option<crate::shapes::thread::CallEffect>,
}

impl Shape for RestoredRead {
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
pub struct TitleFence {
    pub first: String,
}

impl Shape for TitleFence {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let first = shape::required(object, "first", at, shape::text)?;
        Ok(Self { first })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("first", Value::from(self.first.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SlotHolder {
    Thread(SlotHolderThread),
    Run(SlotHolderRun),
    Entry(SlotHolderEntry),
    Call(SlotHolderCall),
}

impl SlotHolder {
    pub const TAGS: &[&str] = &["thread", "run", "entry", "call"];
}

impl Shape for SlotHolder {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "thread" => SlotHolderThread::decode_at(value, at).map(Self::Thread),
            "run" => SlotHolderRun::decode_at(value, at).map(Self::Run),
            "entry" => SlotHolderEntry::decode_at(value, at).map(Self::Entry),
            "call" => SlotHolderCall::decode_at(value, at).map(Self::Call),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Thread(held) => held.encode(),
            Self::Run(held) => held.encode(),
            Self::Entry(held) => held.encode(),
            Self::Call(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotHolderThread {}

impl Shape for SlotHolderThread {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "thread")
        })?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("thread"));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotHolderRun {
    pub id: String,
}

impl Shape for SlotHolderRun {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "run")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("run"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotHolderEntry {
    pub id: String,
}

impl Shape for SlotHolderEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "entry")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("entry"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotHolderCall {
    pub run_id: String,
    pub step_id: String,
    pub index: u64,
}

impl Shape for SlotHolderCall {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "call")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let index = shape::required(object, "index", at, shape::natural)?;
        Ok(Self {
            run_id,
            step_id,
            index,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("call"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("index", Value::Number(self.index as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ThreadEvent {
    Message(ThreadEventMessage),
    MessagePrepared(ThreadEventMessagePrepared),
    MessageBound(ThreadEventMessageBound),
    MessageTaken(ThreadEventMessageTaken),
    MessageWithdrawn(ThreadEventMessageWithdrawn),
    RunStarted(ThreadEventRunStarted),
    RunLive(ThreadEventRunLive),
    StopRequested(ThreadEventStopRequested),
    RunSettled(ThreadEventRunSettled),
    StepEnded(ThreadEventStepEnded),
    ToolResult(ThreadEventToolResult),
    Summary(ThreadEventSummary),
    Rotation(ThreadEventRotation),
    FrontSent(ThreadEventFrontSent),
    ThoughtsRetired(ThreadEventThoughtsRetired),
    Usage(ThreadEventUsage),
    Notice(ThreadEventNotice),
    Skipped(ThreadEventSkipped),
    TurnEnd(ThreadEventTurnEnd),
    Rewind(ThreadEventRewind),
    Redo(ThreadEventRedo),
    Uncompact(ThreadEventUncompact),
    Clear(ThreadEventClear),
    Titled(ThreadEventTitled),
    Configured(ThreadEventConfigured),
    Custom(ThreadEventCustom),
    Slots(ThreadEventSlots),
}

impl ThreadEvent {
    pub const TAGS: &[&str] = &[
        "message",
        "messagePrepared",
        "messageBound",
        "messageTaken",
        "messageWithdrawn",
        "runStarted",
        "runLive",
        "stopRequested",
        "runSettled",
        "stepEnded",
        "toolResult",
        "summary",
        "rotation",
        "frontSent",
        "thoughtsRetired",
        "usage",
        "notice",
        "skipped",
        "turnEnd",
        "rewind",
        "redo",
        "uncompact",
        "clear",
        "titled",
        "configured",
        "custom",
        "slots",
    ];
}

impl Shape for ThreadEvent {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "message" => ThreadEventMessage::decode_at(value, at).map(Self::Message),
            "messagePrepared" => {
                ThreadEventMessagePrepared::decode_at(value, at).map(Self::MessagePrepared)
            }
            "messageBound" => ThreadEventMessageBound::decode_at(value, at).map(Self::MessageBound),
            "messageTaken" => ThreadEventMessageTaken::decode_at(value, at).map(Self::MessageTaken),
            "messageWithdrawn" => {
                ThreadEventMessageWithdrawn::decode_at(value, at).map(Self::MessageWithdrawn)
            }
            "runStarted" => ThreadEventRunStarted::decode_at(value, at).map(Self::RunStarted),
            "runLive" => ThreadEventRunLive::decode_at(value, at).map(Self::RunLive),
            "stopRequested" => {
                ThreadEventStopRequested::decode_at(value, at).map(Self::StopRequested)
            }
            "runSettled" => ThreadEventRunSettled::decode_at(value, at).map(Self::RunSettled),
            "stepEnded" => ThreadEventStepEnded::decode_at(value, at).map(Self::StepEnded),
            "toolResult" => ThreadEventToolResult::decode_at(value, at).map(Self::ToolResult),
            "summary" => ThreadEventSummary::decode_at(value, at).map(Self::Summary),
            "rotation" => ThreadEventRotation::decode_at(value, at).map(Self::Rotation),
            "frontSent" => ThreadEventFrontSent::decode_at(value, at).map(Self::FrontSent),
            "thoughtsRetired" => {
                ThreadEventThoughtsRetired::decode_at(value, at).map(Self::ThoughtsRetired)
            }
            "usage" => ThreadEventUsage::decode_at(value, at).map(Self::Usage),
            "notice" => ThreadEventNotice::decode_at(value, at).map(Self::Notice),
            "skipped" => ThreadEventSkipped::decode_at(value, at).map(Self::Skipped),
            "turnEnd" => ThreadEventTurnEnd::decode_at(value, at).map(Self::TurnEnd),
            "rewind" => ThreadEventRewind::decode_at(value, at).map(Self::Rewind),
            "redo" => ThreadEventRedo::decode_at(value, at).map(Self::Redo),
            "uncompact" => ThreadEventUncompact::decode_at(value, at).map(Self::Uncompact),
            "clear" => ThreadEventClear::decode_at(value, at).map(Self::Clear),
            "titled" => ThreadEventTitled::decode_at(value, at).map(Self::Titled),
            "configured" => ThreadEventConfigured::decode_at(value, at).map(Self::Configured),
            "custom" => ThreadEventCustom::decode_at(value, at).map(Self::Custom),
            "slots" => ThreadEventSlots::decode_at(value, at).map(Self::Slots),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Message(held) => held.encode(),
            Self::MessagePrepared(held) => held.encode(),
            Self::MessageBound(held) => held.encode(),
            Self::MessageTaken(held) => held.encode(),
            Self::MessageWithdrawn(held) => held.encode(),
            Self::RunStarted(held) => held.encode(),
            Self::RunLive(held) => held.encode(),
            Self::StopRequested(held) => held.encode(),
            Self::RunSettled(held) => held.encode(),
            Self::StepEnded(held) => held.encode(),
            Self::ToolResult(held) => held.encode(),
            Self::Summary(held) => held.encode(),
            Self::Rotation(held) => held.encode(),
            Self::FrontSent(held) => held.encode(),
            Self::ThoughtsRetired(held) => held.encode(),
            Self::Usage(held) => held.encode(),
            Self::Notice(held) => held.encode(),
            Self::Skipped(held) => held.encode(),
            Self::TurnEnd(held) => held.encode(),
            Self::Rewind(held) => held.encode(),
            Self::Redo(held) => held.encode(),
            Self::Uncompact(held) => held.encode(),
            Self::Clear(held) => held.encode(),
            Self::Titled(held) => held.encode(),
            Self::Configured(held) => held.encode(),
            Self::Custom(held) => held.encode(),
            Self::Slots(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventMessage {
    pub id: String,
    pub at: f64,
    pub engine: Option<()>,
    pub text: String,
    pub files: Option<String>,
    pub reminders: Option<Vec<crate::shapes::reminder::StoredReminder>>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ThreadEventMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "message")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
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
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            id,
            at: at_field,
            engine,
            text,
            files,
            reminders,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("message"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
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
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventMessagePrepared {
    pub message: String,
    pub files: Option<String>,
    pub reminders: Option<Vec<crate::shapes::reminder::StoredReminder>>,
}

impl Shape for ThreadEventMessagePrepared {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "messagePrepared")
        })?;
        let message = shape::required(object, "message", at, shape::text)?;
        let files = shape::optional(object, "files", at, shape::text)?;
        let reminders = shape::optional(object, "reminders", at, |value, at| {
            shape::list(
                value,
                at,
                crate::shapes::reminder::StoredReminder::decode_at,
            )
        })?;
        Ok(Self {
            message,
            files,
            reminders,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("messagePrepared"));
        object.insert("message", Value::from(self.message.as_str()));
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
pub struct ThreadEventMessageBound {
    pub message: String,
    pub run_id: String,
    pub starts_run: bool,
}

impl Shape for ThreadEventMessageBound {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "messageBound")
        })?;
        let message = shape::required(object, "message", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let starts_run = shape::required(object, "startsRun", at, shape::flag)?;
        Ok(Self {
            message,
            run_id,
            starts_run,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("messageBound"));
        object.insert("message", Value::from(self.message.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("startsRun", Value::Bool(self.starts_run));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventMessageTaken {
    pub message: String,
    pub after: Option<String>,
}

impl Shape for ThreadEventMessageTaken {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "messageTaken")
        })?;
        let message = shape::required(object, "message", at, shape::text)?;
        let after = shape::optional(object, "after", at, shape::text)?;
        Ok(Self { message, after })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("messageTaken"));
        object.insert("message", Value::from(self.message.as_str()));
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventMessageWithdrawn {
    pub message: String,
}

impl Shape for ThreadEventMessageWithdrawn {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "messageWithdrawn")
        })?;
        let message = shape::required(object, "message", at, shape::text)?;
        Ok(Self { message })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("messageWithdrawn"));
        object.insert("message", Value::from(self.message.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventRunStarted {
    pub id: String,
    pub at: f64,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub source: Option<crate::shapes::handoff::HandoffSource>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ThreadEventRunStarted {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "runStarted")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let model = shape::optional(object, "model", at, shape::text)?;
        let effort = shape::optional(object, "effort", at, shape::text)?;
        let source = shape::optional(
            object,
            "source",
            at,
            crate::shapes::handoff::HandoffSource::decode_at,
        )?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            id,
            at: at_field,
            model,
            effort,
            source,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("runStarted"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("at", Value::Number(self.at));
        if let Some(held) = &self.model {
            object.insert("model", Value::from(held.as_str()));
        }
        if let Some(held) = &self.effort {
            object.insert("effort", Value::from(held.as_str()));
        }
        if let Some(held) = &self.source {
            object.insert("source", held.encode());
        }
        if let Some(held) = &self.slots {
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventRunLive {
    pub run_id: String,
    pub at: f64,
}

impl Shape for ThreadEventRunLive {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "runLive")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        Ok(Self {
            run_id,
            at: at_field,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("runLive"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventStopRequested {
    pub run_id: String,
    pub at: f64,
}

impl Shape for ThreadEventStopRequested {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "stopRequested")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        Ok(Self {
            run_id,
            at: at_field,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("stopRequested"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventRunSettled {
    pub run_id: String,
    pub at: f64,
    pub end: crate::shapes::thread::RunEnd,
}

impl Shape for ThreadEventRunSettled {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "runSettled")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let end = shape::required(object, "end", at, crate::shapes::thread::RunEnd::decode_at)?;
        Ok(Self {
            run_id,
            at: at_field,
            end,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("runSettled"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("end", self.end.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventStepEnded {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub producer: crate::shapes::thread::StepProducer,
    pub parts: Vec<crate::shapes::thread::StepPart>,
    pub finish: Option<String>,
    pub tokens: Option<crate::shapes::thread::StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
    pub generation: Option<String>,
}

impl Shape for ThreadEventStepEnded {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "stepEnded")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let producer = shape::required(
            object,
            "producer",
            at,
            crate::shapes::thread::StepProducer::decode_at,
        )?;
        let parts = shape::required(object, "parts", at, |value, at| {
            shape::list(value, at, crate::shapes::thread::StepPart::decode_at)
        })?;
        let finish = shape::optional(object, "finish", at, shape::text)?;
        let tokens = shape::optional(
            object,
            "tokens",
            at,
            crate::shapes::thread::StepTokens::decode_at,
        )?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        let generation = shape::optional(object, "generation", at, shape::text)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            producer,
            parts,
            finish,
            tokens,
            cost,
            generation,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("stepEnded"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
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
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventToolResult {
    pub run_id: String,
    pub step_id: String,
    pub index: u64,
    pub status: crate::shapes::thread::CallStatus,
    pub effect: Option<crate::shapes::thread::CallEffect>,
    pub error: Option<ThreadEventToolResultError>,
    pub result: ThreadEventToolResultResult,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ThreadEventToolResult {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "toolResult")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let step_id = shape::required(object, "stepId", at, shape::text)?;
        let index = shape::required(object, "index", at, shape::natural)?;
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
        let error = shape::optional(object, "error", at, ThreadEventToolResultError::decode_at)?;
        let result = shape::required(object, "result", at, ThreadEventToolResultResult::decode_at)?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            run_id,
            step_id,
            index,
            status,
            effect,
            error,
            result,
            slots,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("toolResult"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("stepId", Value::from(self.step_id.as_str()));
        object.insert("index", Value::Number(self.index as f64));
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
pub struct ThreadEventSummary {
    pub id: String,
    pub run_id: Option<String>,
    pub at: f64,
    pub text: String,
    pub covers: crate::shapes::thread::Coverage,
    pub after: Option<String>,
    pub tokens: Option<crate::shapes::thread::StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
    pub dropped: Option<Vec<String>>,
    pub restored: Vec<RestoredRead>,
    pub retired: Vec<crate::shapes::thread::CoveredStep>,
}

impl Shape for ThreadEventSummary {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "summary")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let covers = shape::required(
            object,
            "covers",
            at,
            crate::shapes::thread::Coverage::decode_at,
        )?;
        let after = shape::optional(object, "after", at, shape::text)?;
        let tokens = shape::optional(
            object,
            "tokens",
            at,
            crate::shapes::thread::StepTokens::decode_at,
        )?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        let dropped = shape::optional(object, "dropped", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let restored = shape::required(object, "restored", at, |value, at| {
            shape::list(value, at, RestoredRead::decode_at)
        })?;
        let retired = shape::required(object, "retired", at, |value, at| {
            shape::list(value, at, crate::shapes::thread::CoveredStep::decode_at)
        })?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            text,
            covers,
            after,
            tokens,
            cost,
            dropped,
            restored,
            retired,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("summary"));
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("at", Value::Number(self.at));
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
        if let Some(held) = &self.dropped {
            object.insert(
                "dropped",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        object.insert(
            "restored",
            Value::Array(self.restored.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "retired",
            Value::Array(self.retired.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventRotation {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub covers: crate::shapes::thread::Coverage,
    pub after: Option<String>,
}

impl Shape for ThreadEventRotation {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "rotation")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let covers = shape::required(
            object,
            "covers",
            at,
            crate::shapes::thread::Coverage::decode_at,
        )?;
        let after = shape::optional(object, "after", at, shape::text)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            covers,
            after,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("rotation"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("covers", self.covers.encode());
        if let Some(held) = &self.after {
            object.insert("after", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventFrontSent {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub front: String,
    pub fixed: String,
    pub history: String,
    pub lifetime_ms: f64,
}

impl Shape for ThreadEventFrontSent {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "frontSent")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let front = shape::required(object, "front", at, shape::text)?;
        let fixed = shape::required(object, "fixed", at, shape::text)?;
        let history = shape::required(object, "history", at, shape::text)?;
        let lifetime_ms = shape::required(object, "lifetimeMs", at, shape::number)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            front,
            fixed,
            history,
            lifetime_ms,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("frontSent"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("front", Value::from(self.front.as_str()));
        object.insert("fixed", Value::from(self.fixed.as_str()));
        object.insert("history", Value::from(self.history.as_str()));
        object.insert("lifetimeMs", Value::Number(self.lifetime_ms));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventThoughtsRetired {
    pub run_id: String,
    pub steps: Vec<crate::shapes::thread::CoveredStep>,
}

impl Shape for ThreadEventThoughtsRetired {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "thoughtsRetired")
        })?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let steps = shape::required(object, "steps", at, |value, at| {
            shape::list(value, at, crate::shapes::thread::CoveredStep::decode_at)
        })?;
        Ok(Self { run_id, steps })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("thoughtsRetired"));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert(
            "steps",
            Value::Array(self.steps.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventUsage {
    pub id: String,
    pub run_id: Option<String>,
    pub at: f64,
    pub tokens: Option<crate::shapes::thread::StepTokens>,
    pub cost: Option<crate::shapes::usage::Cost>,
    pub model: Option<String>,
    pub finish: Option<String>,
    pub provider: Option<String>,
    pub generation: Option<String>,
    pub purpose: Option<ThreadEventUsagePurpose>,
}

impl Shape for ThreadEventUsage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "usage")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let tokens = shape::optional(
            object,
            "tokens",
            at,
            crate::shapes::thread::StepTokens::decode_at,
        )?;
        let cost = shape::optional(object, "cost", at, crate::shapes::usage::Cost::decode_at)?;
        let model = shape::optional(object, "model", at, shape::text)?;
        let finish = shape::optional(object, "finish", at, shape::text)?;
        let provider = shape::optional(object, "provider", at, shape::text)?;
        let generation = shape::optional(object, "generation", at, shape::text)?;
        let purpose = shape::optional(object, "purpose", at, ThreadEventUsagePurpose::decode_at)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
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
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("at", Value::Number(self.at));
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

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventNotice {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub notice: crate::shapes::health::Notice,
}

impl Shape for ThreadEventNotice {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "notice")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let notice = shape::required(
            object,
            "notice",
            at,
            crate::shapes::health::Notice::decode_at,
        )?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            notice,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("notice"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
        object.insert("notice", self.notice.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventSkipped {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub step_id: Option<String>,
    pub entry: String,
    pub label: String,
    pub reason: crate::shapes::provider::SkipReason,
}

impl Shape for ThreadEventSkipped {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "skipped")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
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
            run_id,
            at: at_field,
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
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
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
pub struct ThreadEventTurnEnd {
    pub id: String,
    pub run_id: String,
    pub at: f64,
    pub outcome: crate::shapes::thread::TurnOutcome,
    pub answer: Option<Value>,
    pub question: Option<String>,
    pub issues: Option<Vec<String>>,
    pub last: Option<String>,
}

impl Shape for ThreadEventTurnEnd {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "turnEnd")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::required(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let outcome = shape::required(
            object,
            "outcome",
            at,
            crate::shapes::thread::TurnOutcome::decode_at,
        )?;
        let answer = shape::optional(object, "answer", at, shape::any)?;
        let question = shape::optional(object, "question", at, shape::text)?;
        let issues = shape::optional(object, "issues", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let last = shape::optional(object, "last", at, shape::text)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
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
        object.insert("runId", Value::from(self.run_id.as_str()));
        object.insert("at", Value::Number(self.at));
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
pub struct ThreadEventRewind {
    pub id: String,
    pub at: f64,
    pub entry: String,
    pub runs: Vec<String>,
    pub slots: Option<crate::shapes::thread::Slots>,
}

impl Shape for ThreadEventRewind {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "rewind")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let runs = shape::required(object, "runs", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let slots = shape::optional(object, "slots", at, crate::shapes::thread::decode_slots)?;
        Ok(Self {
            id,
            at: at_field,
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
            object.insert("slots", crate::shapes::thread::encode_slots(held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventRedo {
    pub rewind: String,
}

impl Shape for ThreadEventRedo {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "redo")
        })?;
        let rewind = shape::required(object, "rewind", at, shape::text)?;
        Ok(Self { rewind })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("redo"));
        object.insert("rewind", Value::from(self.rewind.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventUncompact {
    pub summary: String,
}

impl Shape for ThreadEventUncompact {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "uncompact")
        })?;
        let summary = shape::required(object, "summary", at, shape::text)?;
        Ok(Self { summary })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("uncompact"));
        object.insert("summary", Value::from(self.summary.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventClear {
    pub summary: String,
}

impl Shape for ThreadEventClear {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "clear")
        })?;
        let summary = shape::required(object, "summary", at, shape::text)?;
        Ok(Self { summary })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("clear"));
        object.insert("summary", Value::from(self.summary.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventTitled {
    pub title: String,
    pub by: ThreadEventTitledBy,
    pub fence: Option<TitleFence>,
}

impl Shape for ThreadEventTitled {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "titled")
        })?;
        let title = shape::required(object, "title", at, shape::text)?;
        let by = shape::required(object, "by", at, ThreadEventTitledBy::decode_at)?;
        let fence = shape::optional(object, "fence", at, TitleFence::decode_at)?;
        Ok(Self { title, by, fence })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("titled"));
        object.insert("title", Value::from(self.title.as_str()));
        object.insert("by", self.by.encode());
        if let Some(held) = &self.fence {
            object.insert("fence", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventConfigured {
    pub model: String,
    pub effort: Option<String>,
}

impl Shape for ThreadEventConfigured {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "configured")
        })?;
        let model = shape::required(object, "model", at, shape::text)?;
        let effort = shape::optional(object, "effort", at, shape::text)?;
        Ok(Self { model, effort })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("configured"));
        object.insert("model", Value::from(self.model.as_str()));
        if let Some(held) = &self.effort {
            object.insert("effort", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventCustom {
    pub id: String,
    pub run_id: Option<String>,
    pub at: f64,
    pub owner: String,
    pub payload: Value,
}

impl Shape for ThreadEventCustom {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "custom")
        })?;
        let id = shape::required(object, "id", at, shape::text)?;
        let run_id = shape::optional(object, "runId", at, shape::text)?;
        let at_field = shape::required(object, "at", at, shape::number)?;
        let owner = shape::required(object, "owner", at, shape::text)?;
        let payload = shape::required(object, "payload", at, shape::any)?;
        Ok(Self {
            id,
            run_id,
            at: at_field,
            owner,
            payload,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("custom"));
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.run_id {
            object.insert("runId", Value::from(held.as_str()));
        }
        object.insert("at", Value::Number(self.at));
        object.insert("owner", Value::from(self.owner.as_str()));
        object.insert("payload", self.payload.clone());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventSlots {
    pub on: SlotHolder,
    pub name: String,
    pub value: Option<Value>,
}

impl Shape for ThreadEventSlots {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "slots")
        })?;
        let on = shape::required(object, "on", at, SlotHolder::decode_at)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let value_field = shape::optional(object, "value", at, shape::any)?;
        Ok(Self {
            on,
            name,
            value: value_field,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("slots"));
        object.insert("on", self.on.encode());
        object.insert("name", Value::from(self.name.as_str()));
        if let Some(held) = &self.value {
            object.insert("value", held.clone());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEventToolResultError {
    pub code: String,
    pub message: String,
    pub fix: String,
}

impl Shape for ThreadEventToolResultError {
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
pub struct ThreadEventToolResultResult {
    pub text: String,
    pub is_error: bool,
}

impl Shape for ThreadEventToolResultResult {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThreadEventUsagePurpose {
    Title,
    Failed,
    Summary,
}

impl ThreadEventUsagePurpose {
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

impl Shape for ThreadEventUsagePurpose {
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
pub enum ThreadEventTitledBy {
    Person,
    Model,
}

impl ThreadEventTitledBy {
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

impl Shape for ThreadEventTitledBy {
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
pub enum ThreadRefusal {
    UnknownRun,
    SettledRun,
    KnownRun,
    UnknownMessage,
    BoundMessage,
    TakenMessage,
    UnknownStep,
    SettledCall,
    UnknownEntry,
    KnownId,
    NotRewindable,
    NotRedoable,
    Stale,
    Damaged,
    Malformed,
}

impl ThreadRefusal {
    pub const ALL: [Self; 15] = [
        Self::UnknownRun,
        Self::SettledRun,
        Self::KnownRun,
        Self::UnknownMessage,
        Self::BoundMessage,
        Self::TakenMessage,
        Self::UnknownStep,
        Self::SettledCall,
        Self::UnknownEntry,
        Self::KnownId,
        Self::NotRewindable,
        Self::NotRedoable,
        Self::Stale,
        Self::Damaged,
        Self::Malformed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnknownRun => "unknownRun",
            Self::SettledRun => "settledRun",
            Self::KnownRun => "knownRun",
            Self::UnknownMessage => "unknownMessage",
            Self::BoundMessage => "boundMessage",
            Self::TakenMessage => "takenMessage",
            Self::UnknownStep => "unknownStep",
            Self::SettledCall => "settledCall",
            Self::UnknownEntry => "unknownEntry",
            Self::KnownId => "knownId",
            Self::NotRewindable => "notRewindable",
            Self::NotRedoable => "notRedoable",
            Self::Stale => "stale",
            Self::Damaged => "damaged",
            Self::Malformed => "malformed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ThreadRefusal {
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
pub struct ReplaySkip {
    pub at: u64,
    pub why: ReplaySkipWhy,
    pub refusal: Option<ThreadRefusal>,
}

impl Shape for ReplaySkip {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let at_field = shape::required(object, "at", at, shape::natural)?;
        let why = shape::required(object, "why", at, ReplaySkipWhy::decode_at)?;
        let refusal = shape::optional(object, "refusal", at, ThreadRefusal::decode_at)?;
        Ok(Self {
            at: at_field,
            why,
            refusal,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("at", Value::Number(self.at as f64));
        object.insert("why", self.why.encode());
        if let Some(held) = &self.refusal {
            object.insert("refusal", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplaySkipWhy {
    Refused,
    UnknownKind,
    Malformed,
}

impl ReplaySkipWhy {
    pub const ALL: [Self; 3] = [Self::Refused, Self::UnknownKind, Self::Malformed];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::UnknownKind => "unknownKind",
            Self::Malformed => "malformed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ReplaySkipWhy {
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
pub struct Replayed {
    pub thread: crate::shapes::thread::Thread,
    pub skipped: Vec<ReplaySkip>,
}

impl Shape for Replayed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let thread = shape::required(
            object,
            "thread",
            at,
            crate::shapes::thread::Thread::decode_at,
        )?;
        let skipped = shape::required(object, "skipped", at, |value, at| {
            shape::list(value, at, ReplaySkip::decode_at)
        })?;
        Ok(Self { thread, skipped })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("thread", self.thread.encode());
        object.insert(
            "skipped",
            Value::Array(self.skipped.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "RestoredRead" => RestoredRead::decode_at(value, at).map(|held| held.encode()),
        "TitleFence" => TitleFence::decode_at(value, at).map(|held| held.encode()),
        "SlotHolder" => SlotHolder::decode_at(value, at).map(|held| held.encode()),
        "ThreadEvent" => ThreadEvent::decode_at(value, at).map(|held| held.encode()),
        "ThreadRefusal" => ThreadRefusal::decode_at(value, at).map(|held| held.encode()),
        "ReplaySkip" => ReplaySkip::decode_at(value, at).map(|held| held.encode()),
        "Replayed" => Replayed::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
