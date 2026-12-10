//! Generated from schema/shell.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandEnd {
    Exited,
    Signaled,
    TimedOut,
    Cancelled,
}

impl CommandEnd {
    pub const ALL: [Self; 4] = [
        Self::Exited,
        Self::Signaled,
        Self::TimedOut,
        Self::Cancelled,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exited => "exited",
            Self::Signaled => "signaled",
            Self::TimedOut => "timedOut",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for CommandEnd {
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
pub enum JobEndKind {
    Exited,
    Signaled,
    Stopped,
    Lost,
}

impl JobEndKind {
    pub const ALL: [Self; 4] = [Self::Exited, Self::Signaled, Self::Stopped, Self::Lost];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exited => "exited",
            Self::Signaled => "signaled",
            Self::Stopped => "stopped",
            Self::Lost => "lost",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for JobEndKind {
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
pub enum JobStateKind {
    Running,
    Stopping,
    Ended,
}

impl JobStateKind {
    pub const ALL: [Self; 3] = [Self::Running, Self::Stopping, Self::Ended];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Ended => "ended",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for JobStateKind {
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
pub struct RunCommandInput {
    pub command: String,
    pub cwd: Option<String>,
    pub timeout: Option<u64>,
}

impl Shape for RunCommandInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let command = shape::required(object, "command", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let cwd = shape::optional(object, "cwd", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let timeout = shape::optional(object, "timeout", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        Ok(Self {
            command,
            cwd,
            timeout,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("command", Value::from(self.command.as_str()));
        if let Some(held) = &self.cwd {
            object.insert("cwd", Value::from(held.as_str()));
        }
        if let Some(held) = &self.timeout {
            object.insert("timeout", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunCommandOutput {
    pub end: CommandEnd,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub output: String,
    pub omitted: Option<u64>,
    pub tail: Option<String>,
    pub changed: Option<Vec<String>>,
    pub status: Option<()>,
}

impl Shape for RunCommandOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let end = shape::required(object, "end", at, CommandEnd::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let output = shape::required(object, "output", at, shape::text)?;
        let omitted = shape::optional(object, "omitted", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let tail = shape::optional(object, "tail", at, shape::text)?;
        let changed = shape::optional(object, "changed", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let status = shape::optional(object, "status", at, |value, at| {
            shape::is_text(value, at, "unread")
        })?;
        Ok(Self {
            end,
            code,
            signal,
            output,
            omitted,
            tail,
            changed,
            status,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("end", self.end.encode());
        if let Some(held) = &self.code {
            object.insert("code", Value::Number(*held as f64));
        }
        if let Some(held) = &self.signal {
            object.insert("signal", Value::Number(*held as f64));
        }
        object.insert("output", Value::from(self.output.as_str()));
        if let Some(held) = &self.omitted {
            object.insert("omitted", Value::Number(*held as f64));
        }
        if let Some(held) = &self.tail {
            object.insert("tail", Value::from(held.as_str()));
        }
        if let Some(held) = &self.changed {
            object.insert(
                "changed",
                Value::Array(held.iter().map(|held| Value::from(held.as_str())).collect()),
            );
        }
        if self.status.is_some() {
            object.insert("status", Value::from("unread"));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StartJobInput {
    pub command: String,
    pub cwd: Option<String>,
}

impl Shape for StartJobInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let command = shape::required(object, "command", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let cwd = shape::optional(object, "cwd", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { command, cwd })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("command", Value::from(self.command.as_str()));
        if let Some(held) = &self.cwd {
            object.insert("cwd", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StartJobOutput {
    pub job: String,
}

impl Shape for StartJobOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, shape::text)?;
        Ok(Self { job })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadJobInput {
    pub job: String,
    pub cursor: Option<u64>,
}

impl Shape for ReadJobInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let cursor = shape::optional(object, "cursor", at, shape::natural)?;
        Ok(Self { job, cursor })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        if let Some(held) = &self.cursor {
            object.insert("cursor", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadJobOutput {
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub output: String,
    pub next: u64,
    pub dropped: Option<u64>,
    pub more: Option<()>,
}

impl Shape for ReadJobOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let output = shape::required(object, "output", at, shape::text)?;
        let next = shape::required(object, "next", at, shape::natural)?;
        let dropped = shape::optional(object, "dropped", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let more = shape::optional(object, "more", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            state,
            end,
            code,
            signal,
            output,
            next,
            dropped,
            more,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("state", self.state.encode());
        if let Some(held) = &self.end {
            object.insert("end", held.encode());
        }
        if let Some(held) = &self.code {
            object.insert("code", Value::Number(*held as f64));
        }
        if let Some(held) = &self.signal {
            object.insert("signal", Value::Number(*held as f64));
        }
        object.insert("output", Value::from(self.output.as_str()));
        object.insert("next", Value::Number(self.next as f64));
        if let Some(held) = &self.dropped {
            object.insert("dropped", Value::Number(*held as f64));
        }
        if self.more.is_some() {
            object.insert("more", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopJobInput {
    pub job: String,
}

impl Shape for StopJobInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { job })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopJobOutput {
    pub end: JobEndKind,
    pub code: Option<i64>,
    pub signal: Option<i64>,
}

impl Shape for StopJobOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let end = shape::required(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        Ok(Self { end, code, signal })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("end", self.end.encode());
        if let Some(held) = &self.code {
            object.insert("code", Value::Number(*held as f64));
        }
        if let Some(held) = &self.signal {
            object.insert("signal", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListJobsInput {}

impl Shape for ListJobsInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        shape::object(value, at)?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        Value::Object(Object::new())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListedJob {
    pub job: String,
    pub command: String,
    pub cwd: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
}

impl Shape for ListedJob {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, shape::text)?;
        let command = shape::required(object, "command", at, shape::text)?;
        let cwd = shape::required(object, "cwd", at, shape::text)?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        Ok(Self {
            job,
            command,
            cwd,
            state,
            end,
            code,
            signal,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        object.insert("command", Value::from(self.command.as_str()));
        object.insert("cwd", Value::from(self.cwd.as_str()));
        object.insert("state", self.state.encode());
        if let Some(held) = &self.end {
            object.insert("end", held.encode());
        }
        if let Some(held) = &self.code {
            object.insert("code", Value::Number(*held as f64));
        }
        if let Some(held) = &self.signal {
            object.insert("signal", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListJobsOutput {
    pub jobs: Vec<ListedJob>,
}

impl Shape for ListJobsOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let jobs = shape::required(object, "jobs", at, |value, at| {
            shape::list(value, at, ListedJob::decode_at)
        })?;
        Ok(Self { jobs })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "jobs",
            Value::Array(self.jobs.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "CommandEnd" => CommandEnd::decode_at(value, at).map(|held| held.encode()),
        "JobEndKind" => JobEndKind::decode_at(value, at).map(|held| held.encode()),
        "JobStateKind" => JobStateKind::decode_at(value, at).map(|held| held.encode()),
        "RunCommandInput" => RunCommandInput::decode_at(value, at).map(|held| held.encode()),
        "RunCommandOutput" => RunCommandOutput::decode_at(value, at).map(|held| held.encode()),
        "StartJobInput" => StartJobInput::decode_at(value, at).map(|held| held.encode()),
        "StartJobOutput" => StartJobOutput::decode_at(value, at).map(|held| held.encode()),
        "ReadJobInput" => ReadJobInput::decode_at(value, at).map(|held| held.encode()),
        "ReadJobOutput" => ReadJobOutput::decode_at(value, at).map(|held| held.encode()),
        "StopJobInput" => StopJobInput::decode_at(value, at).map(|held| held.encode()),
        "StopJobOutput" => StopJobOutput::decode_at(value, at).map(|held| held.encode()),
        "ListJobsInput" => ListJobsInput::decode_at(value, at).map(|held| held.encode()),
        "ListedJob" => ListedJob::decode_at(value, at).map(|held| held.encode()),
        "ListJobsOutput" => ListJobsOutput::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
