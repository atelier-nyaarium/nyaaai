//! Generated from schema/sessions.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CliName {
    Claude,
    Opencode,
    Copilot,
}

impl CliName {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Opencode, Self::Copilot];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Opencode => "opencode",
            Self::Copilot => "copilot",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for CliName {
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
pub struct InstalledCli {
    pub cli: CliName,
    pub program: String,
    pub version: Option<String>,
    pub proven: bool,
}

impl Shape for InstalledCli {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let cli = shape::required(object, "cli", at, CliName::decode_at)?;
        let program = shape::required(object, "program", at, shape::text)?;
        let version = shape::optional(object, "version", at, shape::text)?;
        let proven = shape::required(object, "proven", at, shape::flag)?;
        Ok(Self {
            cli,
            program,
            version,
            proven,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("cli", self.cli.encode());
        object.insert("program", Value::from(self.program.as_str()));
        if let Some(held) = &self.version {
            object.insert("version", Value::from(held.as_str()));
        }
        object.insert("proven", Value::Bool(self.proven));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    pub cli: CliName,
    pub id: String,
    pub folder: Option<String>,
    pub title: Option<String>,
    pub updated_at: i64,
}

impl Shape for SessionInfo {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let cli = shape::required(object, "cli", at, CliName::decode_at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let folder = shape::optional(object, "folder", at, shape::text)?;
        let title = shape::optional(object, "title", at, shape::text)?;
        let updated_at = shape::required(object, "updatedAt", at, shape::integer)?;
        Ok(Self {
            cli,
            id,
            folder,
            title,
            updated_at,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("cli", self.cli.encode());
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.folder {
            object.insert("folder", Value::from(held.as_str()));
        }
        if let Some(held) = &self.title {
            object.insert("title", Value::from(held.as_str()));
        }
        object.insert("updatedAt", Value::Number(self.updated_at as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
}

impl Shape for Command {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let program = shape::required(object, "program", at, shape::text)?;
        let args = shape::required(object, "args", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let cwd = shape::required(object, "cwd", at, shape::text)?;
        Ok(Self { program, args, cwd })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("program", Value::from(self.program.as_str()));
        object.insert(
            "args",
            Value::Array(
                self.args
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        object.insert("cwd", Value::from(self.cwd.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionRead {
    pub handoff: crate::shapes::handoff::Handoff,
    pub folder: Option<String>,
}

impl Shape for SessionRead {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let handoff = shape::required(
            object,
            "handoff",
            at,
            crate::shapes::handoff::Handoff::decode_at,
        )?;
        let folder = shape::optional(object, "folder", at, shape::text)?;
        Ok(Self { handoff, folder })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("handoff", self.handoff.encode());
        if let Some(held) = &self.folder {
            object.insert("folder", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionWritten {
    pub cli: CliName,
    pub id: String,
    pub folder: String,
    pub open: Command,
}

impl Shape for SessionWritten {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let cli = shape::required(object, "cli", at, CliName::decode_at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let folder = shape::required(object, "folder", at, shape::text)?;
        let open = shape::required(object, "open", at, Command::decode_at)?;
        Ok(Self {
            cli,
            id,
            folder,
            open,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(true));
        object.insert("cli", self.cli.encode());
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("folder", Value::from(self.folder.as_str()));
        object.insert("open", self.open.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionMessage {
    pub id: String,
    pub text: String,
    pub time: Option<String>,
}

impl Shape for SessionMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let time = shape::optional(object, "time", at, shape::text)?;
        Ok(Self { id, text, time })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        if let Some(held) = &self.time {
            object.insert("time", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionRefusal {
    NotFound,
    Damaged,
    NoConversation,
    NotInstalled,
    UnprovenVersion,
    NoKnownPlace,
    BadModel,
    CliRefused,
    CannotCompact,
    NotSupported,
    Cancelled,
    Failed,
}

impl SessionRefusal {
    pub const ALL: [Self; 12] = [
        Self::NotFound,
        Self::Damaged,
        Self::NoConversation,
        Self::NotInstalled,
        Self::UnprovenVersion,
        Self::NoKnownPlace,
        Self::BadModel,
        Self::CliRefused,
        Self::CannotCompact,
        Self::NotSupported,
        Self::Cancelled,
        Self::Failed,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::Damaged => "damaged",
            Self::NoConversation => "no_conversation",
            Self::NotInstalled => "not_installed",
            Self::UnprovenVersion => "unproven_version",
            Self::NoKnownPlace => "no_known_place",
            Self::BadModel => "bad_model",
            Self::CliRefused => "cli_refused",
            Self::CannotCompact => "cannot_compact",
            Self::NotSupported => "not_supported",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for SessionRefusal {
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
pub struct SessionRefused {
    pub reason: SessionRefusal,
    pub detail: String,
    pub cut: Option<crate::shapes::session_cut::CutRefusal>,
    pub handoff: Option<crate::shapes::handoff::Handoff>,
}

impl Shape for SessionRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "ok", at, |value, at| {
            shape::is_flag(value, at, false)
        })?;
        let reason = shape::required(object, "reason", at, SessionRefusal::decode_at)?;
        let detail = shape::required(object, "detail", at, shape::text)?;
        let cut = shape::optional(
            object,
            "cut",
            at,
            crate::shapes::session_cut::CutRefusal::decode_at,
        )?;
        let handoff = shape::optional(
            object,
            "handoff",
            at,
            crate::shapes::handoff::Handoff::decode_at,
        )?;
        Ok(Self {
            reason,
            detail,
            cut,
            handoff,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("ok", Value::Bool(false));
        object.insert("reason", self.reason.encode());
        object.insert("detail", Value::from(self.detail.as_str()));
        if let Some(held) = &self.cut {
            object.insert("cut", held.encode());
        }
        if let Some(held) = &self.handoff {
            object.insert("handoff", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MoveCommand {
    pub cli: CliName,
    pub id: String,
    pub folder: String,
}

impl Shape for MoveCommand {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let cli = shape::required(object, "cli", at, CliName::decode_at)?;
        let id = shape::required(object, "id", at, shape::text)?;
        let folder = shape::required(object, "folder", at, shape::text)?;
        Ok(Self { cli, id, folder })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("cli", self.cli.encode());
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("folder", Value::from(self.folder.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MoveOutcome {
    SessionWritten(SessionWritten),
    SessionRefused(SessionRefused),
}

impl Shape for MoveOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        if let Ok(held) = SessionWritten::decode_at(value, at) {
            return Ok(Self::SessionWritten(held));
        }
        if let Ok(held) = SessionRefused::decode_at(value, at) {
            return Ok(Self::SessionRefused(held));
        }
        Err(shape::refused(at, "no branch matches"))
    }

    fn encode(&self) -> Value {
        match self {
            Self::SessionWritten(held) => held.encode(),
            Self::SessionRefused(held) => held.encode(),
        }
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "CliName" => CliName::decode_at(value, at).map(|held| held.encode()),
        "InstalledCli" => InstalledCli::decode_at(value, at).map(|held| held.encode()),
        "SessionInfo" => SessionInfo::decode_at(value, at).map(|held| held.encode()),
        "Command" => Command::decode_at(value, at).map(|held| held.encode()),
        "SessionRead" => SessionRead::decode_at(value, at).map(|held| held.encode()),
        "SessionWritten" => SessionWritten::decode_at(value, at).map(|held| held.encode()),
        "SessionMessage" => SessionMessage::decode_at(value, at).map(|held| held.encode()),
        "SessionRefusal" => SessionRefusal::decode_at(value, at).map(|held| held.encode()),
        "SessionRefused" => SessionRefused::decode_at(value, at).map(|held| held.encode()),
        "MoveCommand" => MoveCommand::decode_at(value, at).map(|held| held.encode()),
        "MoveOutcome" => MoveOutcome::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
