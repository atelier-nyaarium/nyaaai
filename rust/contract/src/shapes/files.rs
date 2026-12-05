//! Generated from schema/files.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use crate::json::{Object, Value};
use crate::shape::{self, Path, Refused, Shape};

#[derive(Debug, Clone, PartialEq)]
pub struct ReadFileInput {
    pub file: String,
    pub offset: Option<u64>,
    pub limit: Option<u64>,
}

impl Shape for ReadFileInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let offset = shape::optional(object, "offset", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        let limit = shape::optional(object, "limit", at, |value, at| {
            shape::natural(value, at).and_then(|held| shape::at_least(held, 1, at))
        })?;
        Ok(Self {
            file,
            offset,
            limit,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        if let Some(held) = &self.offset {
            object.insert("offset", Value::Number(*held as f64));
        }
        if let Some(held) = &self.limit {
            object.insert("limit", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageLines {
    pub from: i64,
    pub to: i64,
    pub of: i64,
}

impl Shape for PageLines {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let from = shape::required(object, "from", at, shape::integer)?;
        let to = shape::required(object, "to", at, shape::integer)?;
        let of = shape::required(object, "of", at, shape::integer)?;
        Ok(Self { from, to, of })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("from", Value::Number(self.from as f64));
        object.insert("to", Value::Number(self.to as f64));
        object.insert("of", Value::Number(self.of as f64));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadFileOutput {
    pub file: String,
    pub text: String,
    pub lines: PageLines,
}

impl Shape for ReadFileOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, shape::text)?;
        let text = shape::required(object, "text", at, shape::text)?;
        let lines = shape::required(object, "lines", at, PageLines::decode_at)?;
        Ok(Self { file, text, lines })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        object.insert("lines", self.lines.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListFolderInput {
    pub folder: String,
}

impl Shape for ListFolderInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let folder = shape::required(object, "folder", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { folder })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("folder", Value::from(self.folder.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListedKind {
    File,
    Folder,
    Link,
}

impl ListedKind {
    pub const ALL: [Self; 3] = [Self::File, Self::Folder, Self::Link];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Folder => "folder",
            Self::Link => "link",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for ListedKind {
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
pub struct ListedEntry {
    pub name: String,
    pub kind: ListedKind,
}

impl Shape for ListedEntry {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let name = shape::required(object, "name", at, shape::text)?;
        let kind = shape::required(object, "kind", at, ListedKind::decode_at)?;
        Ok(Self { name, kind })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("name", Value::from(self.name.as_str()));
        object.insert("kind", self.kind.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListFolderOutput {
    pub folder: String,
    pub entries: Vec<ListedEntry>,
    pub truncated: Option<()>,
}

impl Shape for ListFolderOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let folder = shape::required(object, "folder", at, shape::text)?;
        let entries = shape::required(object, "entries", at, |value, at| {
            shape::list(value, at, ListedEntry::decode_at)
        })?;
        let truncated = shape::optional(object, "truncated", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            folder,
            entries,
            truncated,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("folder", Value::from(self.folder.as_str()));
        object.insert(
            "entries",
            Value::Array(self.entries.iter().map(|held| held.encode()).collect()),
        );
        if self.truncated.is_some() {
            object.insert("truncated", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FindFilesInput {
    pub pattern: String,
}

impl Shape for FindFilesInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let pattern = shape::required(object, "pattern", at, |value, at| {
            shape::text_within(value, at, Some(1), Some(256))
        })?;
        Ok(Self { pattern })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("pattern", Value::from(self.pattern.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FindFilesOutput {
    pub files: Vec<String>,
    pub truncated: Option<()>,
}

impl Shape for FindFilesOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let files = shape::required(object, "files", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        let truncated = shape::optional(object, "truncated", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self { files, truncated })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "files",
            Value::Array(
                self.files
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        if self.truncated.is_some() {
            object.insert("truncated", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrepMode {
    Text,
    Regex,
}

impl GrepMode {
    pub const ALL: [Self; 2] = [Self::Text, Self::Regex];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Regex => "regex",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for GrepMode {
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
pub struct GrepInput {
    pub pattern: String,
    pub mode: Option<GrepMode>,
    pub path: Option<String>,
    pub limit: Option<u64>,
}

impl Shape for GrepInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let pattern = shape::required(object, "pattern", at, |value, at| {
            shape::text_within(value, at, Some(1), Some(2000))
        })?;
        let mode = shape::optional(object, "mode", at, GrepMode::decode_at)?;
        let path = shape::optional(object, "path", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let limit = shape::optional(object, "limit", at, |value, at| {
            shape::natural(value, at)
                .and_then(|held| shape::at_least(held, 1, at))
                .and_then(|held| shape::at_most(held, 200, at))
        })?;
        Ok(Self {
            pattern,
            mode,
            path,
            limit,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("pattern", Value::from(self.pattern.as_str()));
        if let Some(held) = &self.mode {
            object.insert("mode", held.encode());
        }
        if let Some(held) = &self.path {
            object.insert("path", Value::from(held.as_str()));
        }
        if let Some(held) = &self.limit {
            object.insert("limit", Value::Number(*held as f64));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrepMatch {
    pub file: String,
    pub line: i64,
    pub column: i64,
    pub text: String,
}

impl Shape for GrepMatch {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, shape::text)?;
        let line = shape::required(object, "line", at, shape::integer)?;
        let column = shape::required(object, "column", at, shape::integer)?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self {
            file,
            line,
            column,
            text,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("line", Value::Number(self.line as f64));
        object.insert("column", Value::Number(self.column as f64));
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrepOutput {
    pub matches: Vec<GrepMatch>,
    pub truncated: Option<()>,
    pub scan_incomplete: Option<()>,
}

impl Shape for GrepOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let matches = shape::required(object, "matches", at, |value, at| {
            shape::list(value, at, GrepMatch::decode_at)
        })?;
        let truncated = shape::optional(object, "truncated", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let scan_incomplete = shape::optional(object, "scanIncomplete", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        Ok(Self {
            matches,
            truncated,
            scan_incomplete,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "matches",
            Value::Array(self.matches.iter().map(|held| held.encode()).collect()),
        );
        if self.truncated.is_some() {
            object.insert("truncated", Value::Bool(true));
        }
        if self.scan_incomplete.is_some() {
            object.insert("scanIncomplete", Value::Bool(true));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WriteFileInput {
    pub file: String,
    pub text: String,
}

impl Shape for WriteFileInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self { file, text })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditFileInput {
    pub file: String,
    pub old_text: String,
    pub new_text: String,
    pub replace_all: Option<bool>,
}

impl Shape for EditFileInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let old_text = shape::required(object, "oldText", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let new_text = shape::required(object, "newText", at, shape::text)?;
        let replace_all = shape::optional(object, "replaceAll", at, shape::flag)?;
        Ok(Self {
            file,
            old_text,
            new_text,
            replace_all,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("oldText", Value::from(self.old_text.as_str()));
        object.insert("newText", Value::from(self.new_text.as_str()));
        if let Some(held) = &self.replace_all {
            object.insert("replaceAll", Value::Bool(*held));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateFileInput {
    pub file: String,
    pub text: String,
}

impl Shape for CreateFileInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let text = shape::required(object, "text", at, shape::text)?;
        Ok(Self { file, text })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        object.insert("text", Value::from(self.text.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeleteFileInput {
    pub file: String,
}

impl Shape for DeleteFileInput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WrittenOutput {
    pub file: String,
}

impl Shape for WrittenOutput {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let file = shape::required(object, "file", at, shape::text)?;
        Ok(Self { file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("file", Value::from(self.file.as_str()));
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "ReadFileInput" => ReadFileInput::decode_at(value, at).map(|held| held.encode()),
        "PageLines" => PageLines::decode_at(value, at).map(|held| held.encode()),
        "ReadFileOutput" => ReadFileOutput::decode_at(value, at).map(|held| held.encode()),
        "ListFolderInput" => ListFolderInput::decode_at(value, at).map(|held| held.encode()),
        "ListedKind" => ListedKind::decode_at(value, at).map(|held| held.encode()),
        "ListedEntry" => ListedEntry::decode_at(value, at).map(|held| held.encode()),
        "ListFolderOutput" => ListFolderOutput::decode_at(value, at).map(|held| held.encode()),
        "FindFilesInput" => FindFilesInput::decode_at(value, at).map(|held| held.encode()),
        "FindFilesOutput" => FindFilesOutput::decode_at(value, at).map(|held| held.encode()),
        "GrepMode" => GrepMode::decode_at(value, at).map(|held| held.encode()),
        "GrepInput" => GrepInput::decode_at(value, at).map(|held| held.encode()),
        "GrepMatch" => GrepMatch::decode_at(value, at).map(|held| held.encode()),
        "GrepOutput" => GrepOutput::decode_at(value, at).map(|held| held.encode()),
        "WriteFileInput" => WriteFileInput::decode_at(value, at).map(|held| held.encode()),
        "EditFileInput" => EditFileInput::decode_at(value, at).map(|held| held.encode()),
        "CreateFileInput" => CreateFileInput::decode_at(value, at).map(|held| held.encode()),
        "DeleteFileInput" => DeleteFileInput::decode_at(value, at).map(|held| held.encode()),
        "WrittenOutput" => WrittenOutput::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
