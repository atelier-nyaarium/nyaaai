//! Generated from schema/shell.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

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
pub struct JobStatus {
    pub job: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
}

impl Shape for JobStatus {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShownLines {
    pub from: i64,
    pub to: i64,
}

impl Shape for ShownLines {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let from = shape::required(object, "from", at, shape::integer)?;
        let to = shape::required(object, "to", at, shape::integer)?;
        Ok(Self { from, to })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("from", Value::Number(self.from as f64));
        object.insert("to", Value::Number(self.to as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunCommandInput {
    pub command: String,
    pub cwd: Option<String>,
    pub wait: Option<u64>,
    pub reminders: Option<u64>,
    pub mute: Option<String>,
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
        let wait = shape::optional(object, "wait", at, shape::natural)?;
        let reminders = shape::optional(object, "reminders", at, shape::natural)?;
        let mute = shape::optional(object, "mute", at, shape::text)?;
        Ok(Self {
            command,
            cwd,
            wait,
            reminders,
            mute,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("command", Value::from(self.command.as_str()));
        if let Some(held) = &self.cwd {
            object.insert("cwd", Value::from(held.as_str()));
        }
        if let Some(held) = &self.wait {
            object.insert("wait", Value::Number(*held as f64));
        }
        if let Some(held) = &self.reminders {
            object.insert("reminders", Value::Number(*held as f64));
        }
        if let Some(held) = &self.mute {
            object.insert("mute", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunCommandOutput {
    pub job: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
    pub output: String,
    pub shown: ShownLines,
    pub dropped: Option<u64>,
    pub changed: Option<Vec<String>>,
    pub status: Option<()>,
}

impl Shape for RunCommandOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        let output = shape::required(object, "output", at, shape::text)?;
        let shown = shape::required(object, "shown", at, ShownLines::decode_at)?;
        let dropped = shape::optional(object, "dropped", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let changed = shape::optional(object, "changed", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let status = shape::optional(object, "status", at, |value, at| {
            shape::is_text(value, at, "unread")
        })?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
            output,
            shown,
            dropped,
            changed,
            status,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        object.insert("output", Value::from(self.output.as_str()));
        object.insert("shown", self.shown.encode());
        if let Some(held) = &self.dropped {
            object.insert("dropped", Value::Number(*held as f64));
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
pub struct ReadJobInput {
    pub job: String,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
    pub pattern: Option<String>,
    pub wait: Option<u64>,
}

impl Shape for ReadJobInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let offset = shape::optional(object, "offset", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let limit = shape::optional(object, "limit", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let pattern = shape::optional(object, "pattern", at, |value, at| {
            shape::text_within(value, at, Some(1), Some(2000))
        })?;
        let wait = shape::optional(object, "wait", at, shape::natural)?;
        Ok(Self {
            job,
            offset,
            limit,
            pattern,
            wait,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        if let Some(held) = &self.offset {
            object.insert("offset", Value::Number(*held as f64));
        }
        if let Some(held) = &self.limit {
            object.insert("limit", Value::Number(*held as f64));
        }
        if let Some(held) = &self.pattern {
            object.insert("pattern", Value::from(held.as_str()));
        }
        if let Some(held) = &self.wait {
            object.insert("wait", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadJobOutput {
    pub job: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
    pub text: String,
    pub shown: ShownLines,
    pub dropped: Option<u64>,
    pub matches: Option<u64>,
    pub scan_incomplete: Option<()>,
}

impl Shape for ReadJobOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let shown = shape::required(object, "shown", at, ShownLines::decode_at)?;
        let dropped = shape::optional(object, "dropped", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let matches = shape::optional(object, "matches", at, shape::natural)?;
        let scan_incomplete = shape::optional(object, "scanIncomplete", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
            text,
            shown,
            dropped,
            matches,
            scan_incomplete,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        object.insert("text", Value::from(self.text.as_str()));
        object.insert("shown", self.shown.encode());
        if let Some(held) = &self.dropped {
            object.insert("dropped", Value::Number(*held as f64));
        }
        if let Some(held) = &self.matches {
            object.insert("matches", Value::Number(*held as f64));
        }
        if self.scan_incomplete.is_some() {
            object.insert("scanIncomplete", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WriteJobInput {
    pub job: String,
    pub text: Option<String>,
    pub end: Option<()>,
    pub wait: Option<u64>,
}

impl Shape for WriteJobInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let text = shape::optional(object, "text", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let end = shape::optional(object, "end", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let wait = shape::optional(object, "wait", at, shape::natural)?;
        Ok(Self {
            job,
            text,
            end,
            wait,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        if let Some(held) = &self.text {
            object.insert("text", Value::from(held.as_str()));
        }
        if self.end.is_some() {
            object.insert("end", Value::Bool(true));
        }
        if let Some(held) = &self.wait {
            object.insert("wait", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WriteJobOutput {
    pub job: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
    pub output: String,
    pub shown: ShownLines,
    pub dropped: Option<u64>,
    pub changed: Option<Vec<String>>,
    pub status: Option<()>,
}

impl Shape for WriteJobOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        let output = shape::required(object, "output", at, shape::text)?;
        let shown = shape::required(object, "shown", at, ShownLines::decode_at)?;
        let dropped = shape::optional(object, "dropped", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let changed = shape::optional(object, "changed", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let status = shape::optional(object, "status", at, |value, at| {
            shape::is_text(value, at, "unread")
        })?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
            output,
            shown,
            dropped,
            changed,
            status,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        object.insert("output", Value::from(self.output.as_str()));
        object.insert("shown", self.shown.encode());
        if let Some(held) = &self.dropped {
            object.insert("dropped", Value::Number(*held as f64));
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
pub struct SetJobRemindersInput {
    pub job: String,
    pub reminders: Option<u64>,
    pub mute: Option<String>,
}

impl Shape for SetJobRemindersInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let reminders = shape::optional(object, "reminders", at, shape::natural)?;
        let mute = shape::optional(object, "mute", at, shape::text)?;
        Ok(Self {
            job,
            reminders,
            mute,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
        if let Some(held) = &self.reminders {
            object.insert("reminders", Value::Number(*held as f64));
        }
        if let Some(held) = &self.mute {
            object.insert("mute", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetJobRemindersOutput {
    pub job: String,
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
    pub reminders: u64,
    pub mute: Option<String>,
}

impl Shape for SetJobRemindersOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        let reminders = shape::required(object, "reminders", at, shape::natural)?;
        let mute = shape::optional(object, "mute", at, shape::text)?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
            reminders,
            mute,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        object.insert("reminders", Value::Number(self.reminders as f64));
        if let Some(held) = &self.mute {
            object.insert("mute", Value::from(held.as_str()));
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
    pub state: JobStateKind,
    pub end: Option<JobEndKind>,
    pub code: Option<i64>,
    pub signal: Option<i64>,
    pub seconds: u64,
    pub quiet: Option<u64>,
    pub lines: u64,
    pub bytes: u64,
    pub command: String,
    pub cwd: String,
    pub reminders: Option<u64>,
    pub mute: Option<String>,
}

impl Shape for ListedJob {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let job = shape::required(object, "job", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let state = shape::required(object, "state", at, JobStateKind::decode_at)?;
        let end = shape::optional(object, "end", at, JobEndKind::decode_at)?;
        let code = shape::optional(object, "code", at, shape::integer)?;
        let signal = shape::optional(object, "signal", at, shape::integer)?;
        let seconds = shape::required(object, "seconds", at, shape::natural)?;
        let quiet = shape::optional(object, "quiet", at, shape::natural)?;
        let lines = shape::required(object, "lines", at, shape::natural)?;
        let bytes = shape::required(object, "bytes", at, shape::natural)?;
        let command = shape::required(object, "command", at, shape::text)?;
        let cwd = shape::required(object, "cwd", at, shape::text)?;
        let reminders = shape::optional(object, "reminders", at, shape::natural)?;
        let mute = shape::optional(object, "mute", at, shape::text)?;
        Ok(Self {
            job,
            state,
            end,
            code,
            signal,
            seconds,
            quiet,
            lines,
            bytes,
            command,
            cwd,
            reminders,
            mute,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("job", Value::from(self.job.as_str()));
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
        object.insert("seconds", Value::Number(self.seconds as f64));
        if let Some(held) = &self.quiet {
            object.insert("quiet", Value::Number(*held as f64));
        }
        object.insert("lines", Value::Number(self.lines as f64));
        object.insert("bytes", Value::Number(self.bytes as f64));
        object.insert("command", Value::from(self.command.as_str()));
        object.insert("cwd", Value::from(self.cwd.as_str()));
        if let Some(held) = &self.reminders {
            object.insert("reminders", Value::Number(*held as f64));
        }
        if let Some(held) = &self.mute {
            object.insert("mute", Value::from(held.as_str()));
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
        "JobEndKind" => JobEndKind::decode_at(value, at).map(|held| held.encode()),
        "JobStateKind" => JobStateKind::decode_at(value, at).map(|held| held.encode()),
        "JobStatus" => JobStatus::decode_at(value, at).map(|held| held.encode()),
        "ShownLines" => ShownLines::decode_at(value, at).map(|held| held.encode()),
        "RunCommandInput" => RunCommandInput::decode_at(value, at).map(|held| held.encode()),
        "RunCommandOutput" => RunCommandOutput::decode_at(value, at).map(|held| held.encode()),
        "ReadJobInput" => ReadJobInput::decode_at(value, at).map(|held| held.encode()),
        "ReadJobOutput" => ReadJobOutput::decode_at(value, at).map(|held| held.encode()),
        "WriteJobInput" => WriteJobInput::decode_at(value, at).map(|held| held.encode()),
        "WriteJobOutput" => WriteJobOutput::decode_at(value, at).map(|held| held.encode()),
        "StopJobInput" => StopJobInput::decode_at(value, at).map(|held| held.encode()),
        "SetJobRemindersInput" => {
            SetJobRemindersInput::decode_at(value, at).map(|held| held.encode())
        }
        "SetJobRemindersOutput" => {
            SetJobRemindersOutput::decode_at(value, at).map(|held| held.encode())
        }
        "ListJobsInput" => ListJobsInput::decode_at(value, at).map(|held| held.encode()),
        "ListedJob" => ListedJob::decode_at(value, at).map(|held| held.encode()),
        "ListJobsOutput" => ListJobsOutput::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
