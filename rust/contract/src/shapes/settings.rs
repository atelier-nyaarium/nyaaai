//! Generated from schema/settings.output.json by scripts/contract.ts. Do not edit.

#![allow(
    clippy::enum_variant_names,
    clippy::large_enum_variant,
    clippy::ptr_arg
)]

use std::sync::LazyLock;

use crate::json::{Object, Record, Value};
use crate::pattern::Pattern;
use crate::shape::{self, Path, Refused, Shape};

static PATTERN_1: LazyLock<Option<Pattern>> =
    LazyLock::new(|| Pattern::compile("^\\d{4}-\\d{2}-\\d{2}$", "").ok());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefusalCode {
    Invalid,
    Rejected,
    Unreachable,
    Insecure,
    Changed,
    Missing,
    NoKey,
    KeyUnread,
    NotOffered,
    NoEffort,
    NotInTable,
    NotAdded,
    NotPassed,
    NotRecordable,
    BadRecord,
    TestRunning,
    NoLister,
    Untestable,
    NoTools,
    NoZdrHost,
}

impl RefusalCode {
    pub const ALL: [Self; 20] = [
        Self::Invalid,
        Self::Rejected,
        Self::Unreachable,
        Self::Insecure,
        Self::Changed,
        Self::Missing,
        Self::NoKey,
        Self::KeyUnread,
        Self::NotOffered,
        Self::NoEffort,
        Self::NotInTable,
        Self::NotAdded,
        Self::NotPassed,
        Self::NotRecordable,
        Self::BadRecord,
        Self::TestRunning,
        Self::NoLister,
        Self::Untestable,
        Self::NoTools,
        Self::NoZdrHost,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::Rejected => "rejected",
            Self::Unreachable => "unreachable",
            Self::Insecure => "insecure",
            Self::Changed => "changed",
            Self::Missing => "missing",
            Self::NoKey => "noKey",
            Self::KeyUnread => "keyUnread",
            Self::NotOffered => "notOffered",
            Self::NoEffort => "noEffort",
            Self::NotInTable => "notInTable",
            Self::NotAdded => "notAdded",
            Self::NotPassed => "notPassed",
            Self::NotRecordable => "notRecordable",
            Self::BadRecord => "badRecord",
            Self::TestRunning => "testRunning",
            Self::NoLister => "noLister",
            Self::Untestable => "untestable",
            Self::NoTools => "noTools",
            Self::NoZdrHost => "noZdrHost",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RefusalCode {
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
pub enum FailureCode {
    Cancelled,
    Error,
    Malformed,
    Unsupported,
}

impl FailureCode {
    pub const ALL: [Self; 4] = [
        Self::Cancelled,
        Self::Error,
        Self::Malformed,
        Self::Unsupported,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Error => "error",
            Self::Malformed => "malformed",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for FailureCode {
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
pub struct ModelPick {
    pub picked: Option<String>,
    pub marked: bool,
    pub effort: Option<crate::shapes::step::Effort>,
}

impl Shape for ModelPick {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let picked = shape::optional(object, "picked", at, shape::text)?;
        let marked = shape::required(object, "marked", at, shape::flag)?;
        let effort = shape::optional(object, "effort", at, crate::shapes::step::Effort::decode_at)?;
        Ok(Self {
            picked,
            marked,
            effort,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.picked {
            object.insert("picked", Value::from(held.as_str()));
        }
        object.insert("marked", Value::Bool(self.marked));
        if let Some(held) = &self.effort {
            object.insert("effort", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelOption {
    pub key: String,
    pub label: String,
    pub via: crate::shapes::model::Via,
    pub facts: String,
    pub efforts: Vec<crate::shapes::step::Effort>,
}

impl Shape for ModelOption {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let key = shape::required(object, "key", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let via = shape::required(object, "via", at, crate::shapes::model::Via::decode_at)?;
        let facts = shape::required(object, "facts", at, shape::text)?;
        let efforts = shape::required(object, "efforts", at, |value, at| {
            shape::list(value, at, crate::shapes::step::Effort::decode_at)
        })?;
        Ok(Self {
            key,
            label,
            via,
            facts,
            efforts,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("key", Value::from(self.key.as_str()));
        object.insert("label", Value::from(self.label.as_str()));
        object.insert("via", self.via.encode());
        object.insert("facts", Value::from(self.facts.as_str()));
        object.insert(
            "efforts",
            Value::Array(self.efforts.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UseView {
    pub use_: String,
    pub options: Vec<ModelOption>,
    pub pick: ModelPick,
}

impl Shape for UseView {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let use_ = shape::required(object, "use", at, shape::text)?;
        let options = shape::required(object, "options", at, |value, at| {
            shape::list(value, at, ModelOption::decode_at)
        })?;
        let pick = shape::required(object, "pick", at, ModelPick::decode_at)?;
        Ok(Self {
            use_,
            options,
            pick,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("use", Value::from(self.use_.as_str()));
        object.insert(
            "options",
            Value::Array(self.options.iter().map(|held| held.encode()).collect()),
        );
        object.insert("pick", self.pick.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub key: String,
    pub display: String,
    pub label: String,
    pub via: Option<crate::shapes::model::Via>,
    pub added_by: Option<String>,
    pub shown: bool,
    pub status: TableRowStatus,
    pub warning: Option<String>,
    pub context: Option<f64>,
    pub prompt: Option<(f64, f64)>,
    pub completion: Option<(f64, f64)>,
    pub tools: bool,
    pub schema: bool,
    pub reasoning: bool,
    pub cache: TableRowCache,
}

impl Shape for TableRow {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let key = shape::required(object, "key", at, shape::text)?;
        let display = shape::required(object, "display", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let via = shape::optional(object, "via", at, crate::shapes::model::Via::decode_at)?;
        let added_by = shape::optional(object, "addedBy", at, shape::text)?;
        let shown = shape::required(object, "shown", at, shape::flag)?;
        let status = shape::required(object, "status", at, TableRowStatus::decode_at)?;
        let warning = shape::optional(object, "warning", at, shape::text)?;
        let context = shape::optional(object, "context", at, shape::number)?;
        let prompt = shape::optional(object, "prompt", at, |value, at| {
            shape::tuple(value, at, 2).and_then(|items| {
                Ok((
                    shape::place(items, 0, at, shape::number)?,
                    shape::place(items, 1, at, shape::number)?,
                ))
            })
        })?;
        let completion = shape::optional(object, "completion", at, |value, at| {
            shape::tuple(value, at, 2).and_then(|items| {
                Ok((
                    shape::place(items, 0, at, shape::number)?,
                    shape::place(items, 1, at, shape::number)?,
                ))
            })
        })?;
        let tools = shape::required(object, "tools", at, shape::flag)?;
        let schema = shape::required(object, "schema", at, shape::flag)?;
        let reasoning = shape::required(object, "reasoning", at, shape::flag)?;
        let cache = shape::required(object, "cache", at, TableRowCache::decode_at)?;
        Ok(Self {
            key,
            display,
            label,
            via,
            added_by,
            shown,
            status,
            warning,
            context,
            prompt,
            completion,
            tools,
            schema,
            reasoning,
            cache,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("key", Value::from(self.key.as_str()));
        object.insert("display", Value::from(self.display.as_str()));
        object.insert("label", Value::from(self.label.as_str()));
        if let Some(held) = &self.via {
            object.insert("via", held.encode());
        }
        if let Some(held) = &self.added_by {
            object.insert("addedBy", Value::from(held.as_str()));
        }
        object.insert("shown", Value::Bool(self.shown));
        object.insert("status", self.status.encode());
        if let Some(held) = &self.warning {
            object.insert("warning", Value::from(held.as_str()));
        }
        if let Some(held) = &self.context {
            object.insert("context", Value::Number(*held));
        }
        if let Some(held) = &self.prompt {
            object.insert(
                "prompt",
                Value::Array(vec![Value::Number(held.0), Value::Number(held.1)]),
            );
        }
        if let Some(held) = &self.completion {
            object.insert(
                "completion",
                Value::Array(vec![Value::Number(held.0), Value::Number(held.1)]),
            );
        }
        object.insert("tools", Value::Bool(self.tools));
        object.insert("schema", Value::Bool(self.schema));
        object.insert("reasoning", Value::Bool(self.reasoning));
        object.insert("cache", self.cache.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableRowStatus {
    Ok,
    Retired,
    NoZdrHost,
    NoTools,
    Unknown,
}

impl TableRowStatus {
    pub const ALL: [Self; 5] = [
        Self::Ok,
        Self::Retired,
        Self::NoZdrHost,
        Self::NoTools,
        Self::Unknown,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Retired => "retired",
            Self::NoZdrHost => "noZdrHost",
            Self::NoTools => "noTools",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for TableRowStatus {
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
pub enum TableRowCache {
    Implicit,
    Explicit,
    None,
}

impl TableRowCache {
    pub const ALL: [Self; 3] = [Self::Implicit, Self::Explicit, Self::None];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Implicit => "implicit",
            Self::Explicit => "explicit",
            Self::None => "none",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for TableRowCache {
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
pub struct TableGroup {
    pub entry: Option<String>,
    pub label: String,
    pub rows: Vec<TableRow>,
}

impl Shape for TableGroup {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let entry = shape::optional(object, "entry", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let rows = shape::required(object, "rows", at, |value, at| {
            shape::list(value, at, TableRow::decode_at)
        })?;
        Ok(Self { entry, label, rows })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        if let Some(held) = &self.entry {
            object.insert("entry", Value::from(held.as_str()));
        }
        object.insert("label", Value::from(self.label.as_str()));
        object.insert(
            "rows",
            Value::Array(self.rows.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelsView {
    pub uses: Vec<UseView>,
    pub table: Vec<TableGroup>,
}

impl Shape for ModelsView {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let uses = shape::required(object, "uses", at, |value, at| {
            shape::list(value, at, UseView::decode_at)
        })?;
        let table = shape::required(object, "table", at, |value, at| {
            shape::list(value, at, TableGroup::decode_at)
        })?;
        Ok(Self { uses, table })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "uses",
            Value::Array(self.uses.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "table",
            Value::Array(self.table.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Check {
    ToolPlus,
    Recovery,
    Reasoning,
    Schema,
    Cache,
}

impl Check {
    pub const ALL: [Self; 5] = [
        Self::ToolPlus,
        Self::Recovery,
        Self::Reasoning,
        Self::Schema,
        Self::Cache,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ToolPlus => "toolPlus",
            Self::Recovery => "recovery",
            Self::Reasoning => "reasoning",
            Self::Schema => "schema",
            Self::Cache => "cache",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for Check {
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
pub enum TestVerdict {
    Passed(TestVerdictPassed),
    Failed(TestVerdictFailed),
}

impl Shape for TestVerdict {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "passed" => TestVerdictPassed::decode_at(value, at).map(Self::Passed),
            "failed" => TestVerdictFailed::decode_at(value, at).map(Self::Failed),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Passed(held) => held.encode(),
            Self::Failed(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestVerdictPassed {}

impl Shape for TestVerdictPassed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "passed")
        })?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("passed"));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestVerdictFailed {
    pub gate: TestVerdictFailedGate,
}

impl Shape for TestVerdictFailed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "failed")
        })?;
        let gate = shape::required(object, "gate", at, TestVerdictFailedGate::decode_at)?;
        Ok(Self { gate })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("failed"));
        object.insert("gate", self.gate.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TestVerdictFailedGate {
    ToolPlus,
    Recovery,
    Reasoning,
}

impl TestVerdictFailedGate {
    pub const ALL: [Self; 3] = [Self::ToolPlus, Self::Recovery, Self::Reasoning];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ToolPlus => "toolPlus",
            Self::Recovery => "recovery",
            Self::Reasoning => "reasoning",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for TestVerdictFailedGate {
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
pub struct RecordView {
    pub checks: RecordViewChecks,
    pub cache: RecordViewCache,
    pub cost: f64,
    pub date: String,
    pub verdict: TestVerdict,
    pub added: bool,
    pub estimated: bool,
}

impl Shape for RecordView {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let checks = shape::required(object, "checks", at, RecordViewChecks::decode_at)?;
        let cache = shape::required(object, "cache", at, RecordViewCache::decode_at)?;
        let cost = shape::required(object, "cost", at, |value, at| {
            shape::number(value, at).and_then(|held| shape::at_least(held, 0.0, at))
        })?;
        let date = shape::required(object, "date", at, |value, at| {
            shape::text(value, at)
                .and_then(|held| shape::matches(PATTERN_1.as_ref(), held, at, None))
        })?;
        let verdict = shape::required(object, "verdict", at, TestVerdict::decode_at)?;
        let added = shape::required(object, "added", at, shape::flag)?;
        let estimated = shape::required(object, "estimated", at, shape::flag)?;
        Ok(Self {
            checks,
            cache,
            cost,
            date,
            verdict,
            added,
            estimated,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("checks", self.checks.encode());
        object.insert("cache", self.cache.encode());
        object.insert("cost", Value::Number(self.cost));
        object.insert("date", Value::from(self.date.as_str()));
        object.insert("verdict", self.verdict.encode());
        object.insert("added", Value::Bool(self.added));
        object.insert("estimated", Value::Bool(self.estimated));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordViewChecks {
    pub tool_plus: RecordViewChecksToolPlus,
    pub recovery: RecordViewChecksRecovery,
    pub reasoning: RecordViewChecksReasoning,
    pub schema: RecordViewChecksSchema,
}

impl Shape for RecordViewChecks {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let tool_plus =
            shape::required(object, "toolPlus", at, RecordViewChecksToolPlus::decode_at)?;
        let recovery =
            shape::required(object, "recovery", at, RecordViewChecksRecovery::decode_at)?;
        let reasoning = shape::required(
            object,
            "reasoning",
            at,
            RecordViewChecksReasoning::decode_at,
        )?;
        let schema = shape::required(object, "schema", at, RecordViewChecksSchema::decode_at)?;
        Ok(Self {
            tool_plus,
            recovery,
            reasoning,
            schema,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("toolPlus", self.tool_plus.encode());
        object.insert("recovery", self.recovery.encode());
        object.insert("reasoning", self.reasoning.encode());
        object.insert("schema", self.schema.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecordViewCache {
    Implicit,
    Explicit,
    None,
}

impl RecordViewCache {
    pub const ALL: [Self; 3] = [Self::Implicit, Self::Explicit, Self::None];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Implicit => "implicit",
            Self::Explicit => "explicit",
            Self::None => "none",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RecordViewCache {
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
pub enum RecordViewChecksToolPlus {
    Pass,
    Fail,
    NA,
}

impl RecordViewChecksToolPlus {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Fail, Self::NA];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NA => "n/a",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RecordViewChecksToolPlus {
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
pub enum RecordViewChecksRecovery {
    Pass,
    Fail,
    NA,
}

impl RecordViewChecksRecovery {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Fail, Self::NA];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NA => "n/a",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RecordViewChecksRecovery {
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
pub enum RecordViewChecksReasoning {
    Pass,
    Fail,
    NA,
}

impl RecordViewChecksReasoning {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Fail, Self::NA];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NA => "n/a",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RecordViewChecksReasoning {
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
pub enum RecordViewChecksSchema {
    Pass,
    Fail,
    NA,
}

impl RecordViewChecksSchema {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Fail, Self::NA];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NA => "n/a",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for RecordViewChecksSchema {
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
pub struct CheckState {
    pub done: u64,
    pub passed: u64,
    pub verdict: Option<CheckStateVerdict>,
}

impl Shape for CheckState {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let done = shape::required(object, "done", at, shape::natural)?;
        let passed = shape::required(object, "passed", at, shape::natural)?;
        let verdict = shape::optional(object, "verdict", at, CheckStateVerdict::decode_at)?;
        Ok(Self {
            done,
            passed,
            verdict,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("done", Value::Number(self.done as f64));
        object.insert("passed", Value::Number(self.passed as f64));
        if let Some(held) = &self.verdict {
            object.insert("verdict", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CheckStateVerdict {
    Pass,
    Fail,
    NA,
}

impl CheckStateVerdict {
    pub const ALL: [Self; 3] = [Self::Pass, Self::Fail, Self::NA];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::NA => "n/a",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for CheckStateVerdict {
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
pub enum TestOutcome {
    Tested(TestOutcomeTested),
    Cancelled(TestOutcomeCancelled),
    Unavailable(TestOutcomeUnavailable),
    Refused(TestOutcomeRefused),
    Error(TestOutcomeError),
}

impl Shape for TestOutcome {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "kind", at)? {
            "tested" => TestOutcomeTested::decode_at(value, at).map(Self::Tested),
            "cancelled" => TestOutcomeCancelled::decode_at(value, at).map(Self::Cancelled),
            "unavailable" => TestOutcomeUnavailable::decode_at(value, at).map(Self::Unavailable),
            "refused" => TestOutcomeRefused::decode_at(value, at).map(Self::Refused),
            "error" => TestOutcomeError::decode_at(value, at).map(Self::Error),
            _ => Err(shape::no_branch(at, "kind")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Tested(held) => held.encode(),
            Self::Cancelled(held) => held.encode(),
            Self::Unavailable(held) => held.encode(),
            Self::Refused(held) => held.encode(),
            Self::Error(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestOutcomeTested {
    pub verdict: TestVerdict,
}

impl Shape for TestOutcomeTested {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "tested")
        })?;
        let verdict = shape::required(object, "verdict", at, TestVerdict::decode_at)?;
        Ok(Self { verdict })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("tested"));
        object.insert("verdict", self.verdict.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestOutcomeCancelled {}

impl Shape for TestOutcomeCancelled {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "cancelled")
        })?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("cancelled"));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestOutcomeUnavailable {
    pub status: TestOutcomeUnavailableStatus,
}

impl Shape for TestOutcomeUnavailable {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "unavailable")
        })?;
        let status = shape::required(
            object,
            "status",
            at,
            TestOutcomeUnavailableStatus::decode_at,
        )?;
        Ok(Self { status })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("unavailable"));
        object.insert("status", self.status.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestOutcomeRefused {
    pub code: RefusalCode,
}

impl Shape for TestOutcomeRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "refused")
        })?;
        let code = shape::required(object, "code", at, RefusalCode::decode_at)?;
        Ok(Self { code })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("refused"));
        object.insert("code", self.code.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestOutcomeError {}

impl Shape for TestOutcomeError {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "kind", at, |value, at| {
            shape::is_text(value, at, "error")
        })?;
        Ok(Self {})
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", Value::from("error"));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TestOutcomeUnavailableStatus {
    Ok,
    Retired,
    NoZdrHost,
    NoTools,
    Unknown,
}

impl TestOutcomeUnavailableStatus {
    pub const ALL: [Self; 5] = [
        Self::Ok,
        Self::Retired,
        Self::NoZdrHost,
        Self::NoTools,
        Self::Unknown,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Retired => "retired",
            Self::NoZdrHost => "noZdrHost",
            Self::NoTools => "noTools",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.as_str() == text)
    }
}

impl Shape for TestOutcomeUnavailableStatus {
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
pub struct TestView {
    pub entry: String,
    pub model: String,
    pub label: String,
    pub checks: TestViewChecks,
    pub current: Option<Check>,
    pub spent: f64,
    pub estimated: bool,
    pub free: Option<()>,
    pub outcome: Option<TestOutcome>,
}

impl Shape for TestView {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        let label = shape::required(object, "label", at, shape::text)?;
        let checks = shape::required(object, "checks", at, TestViewChecks::decode_at)?;
        let current = shape::optional(object, "current", at, Check::decode_at)?;
        let spent = shape::required(object, "spent", at, shape::number)?;
        let estimated = shape::required(object, "estimated", at, shape::flag)?;
        let free = shape::optional(object, "free", at, |value, at| {
            shape::is_flag(value, at, true)
        })?;
        let outcome = shape::optional(object, "outcome", at, TestOutcome::decode_at)?;
        Ok(Self {
            entry,
            model,
            label,
            checks,
            current,
            spent,
            estimated,
            free,
            outcome,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        object.insert("label", Value::from(self.label.as_str()));
        object.insert("checks", self.checks.encode());
        if let Some(held) = &self.current {
            object.insert("current", held.encode());
        }
        object.insert("spent", Value::Number(self.spent));
        object.insert("estimated", Value::Bool(self.estimated));
        if self.free.is_some() {
            object.insert("free", Value::Bool(true));
        }
        if let Some(held) = &self.outcome {
            object.insert("outcome", held.encode());
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestViewChecks {
    pub tool_plus: CheckState,
    pub recovery: CheckState,
    pub reasoning: CheckState,
    pub schema: CheckState,
    pub cache: CheckState,
}

impl Shape for TestViewChecks {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let tool_plus = shape::required(object, "toolPlus", at, CheckState::decode_at)?;
        let recovery = shape::required(object, "recovery", at, CheckState::decode_at)?;
        let reasoning = shape::required(object, "reasoning", at, CheckState::decode_at)?;
        let schema = shape::required(object, "schema", at, CheckState::decode_at)?;
        let cache = shape::required(object, "cache", at, CheckState::decode_at)?;
        Ok(Self {
            tool_plus,
            recovery,
            reasoning,
            schema,
            cache,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("toolPlus", self.tool_plus.encode());
        object.insert("recovery", self.recovery.encode());
        object.insert("reasoning", self.reasoning.encode());
        object.insert("schema", self.schema.encode());
        object.insert("cache", self.cache.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSnapshot {
    pub providers: Vec<crate::shapes::provider::ProviderView>,
    pub kinds: Vec<crate::shapes::provider::KindLine>,
    pub models: Option<ModelsView>,
    pub records: Record<Record<RecordView>>,
    pub zdr_only: bool,
    pub test: Option<TestView>,
}

impl Shape for SettingsSnapshot {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        let providers = shape::required(object, "providers", at, |value, at| {
            shape::list(value, at, crate::shapes::provider::ProviderView::decode_at)
        })?;
        let kinds = shape::required(object, "kinds", at, |value, at| {
            shape::list(value, at, crate::shapes::provider::KindLine::decode_at)
        })?;
        let models = shape::required(object, "models", at, |value, at| {
            shape::nullable(value, at, ModelsView::decode_at)
        })?;
        let records = shape::required(object, "records", at, |value, at| {
            shape::record(value, at, |value, at| {
                shape::record(value, at, RecordView::decode_at)
            })
        })?;
        let zdr_only = shape::required(object, "zdrOnly", at, shape::flag)?;
        let test = shape::required(object, "test", at, |value, at| {
            shape::nullable(value, at, TestView::decode_at)
        })?;
        Ok(Self {
            providers,
            kinds,
            models,
            records,
            zdr_only,
            test,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert(
            "providers",
            Value::Array(self.providers.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "kinds",
            Value::Array(self.kinds.iter().map(|held| held.encode()).collect()),
        );
        object.insert(
            "models",
            self.models
                .as_ref()
                .map_or(Value::Null, |held| held.encode()),
        );
        object.insert(
            "records",
            shape::record_value(&self.records, |held| {
                shape::record_value(held, |held| held.encode())
            }),
        );
        object.insert("zdrOnly", Value::Bool(self.zdr_only));
        object.insert(
            "test",
            self.test.as_ref().map_or(Value::Null, |held| held.encode()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AddFields {
    pub kind: crate::shapes::provider::ProviderKindName,
    pub plan: Option<crate::shapes::provider::ProviderPlan>,
    pub label: String,
    pub url: Option<String>,
    pub secret: Option<String>,
}

impl Shape for AddFields {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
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
        let label = shape::required(object, "label", at, shape::text)?;
        let url = shape::optional(object, "url", at, shape::text)?;
        let secret = shape::optional(object, "secret", at, shape::text)?;
        Ok(Self {
            kind,
            plan,
            label,
            url,
            secret,
        })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("kind", self.kind.encode());
        if let Some(held) = &self.plan {
            object.insert("plan", held.encode());
        }
        object.insert("label", Value::from(self.label.as_str()));
        if let Some(held) = &self.url {
            object.insert("url", Value::from(held.as_str()));
        }
        if let Some(held) = &self.secret {
            object.insert("secret", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum PageMessage {
    Hello(PageMessageHello),
    Cancel(PageMessageCancel),
    AddProvider(PageMessageAddProvider),
    EditUrl(PageMessageEditUrl),
    EditKey(PageMessageEditKey),
    ExtraUsage(PageMessageExtraUsage),
    RemoveProvider(PageMessageRemoveProvider),
    ReorderProviders(PageMessageReorderProviders),
    Balance(PageMessageBalance),
    ExportProviders(PageMessageExportProviders),
    ImportProviders(PageMessageImportProviders),
    Browse(PageMessageBrowse),
    Detail(PageMessageDetail),
    Test(PageMessageTest),
    CancelTest(PageMessageCancelTest),
    ClearTest(PageMessageClearTest),
    Usage(PageMessageUsage),
    Pick(PageMessagePick),
    Effort(PageMessageEffort),
    AddModel(PageMessageAddModel),
    RemoveModel(PageMessageRemoveModel),
    ShowModel(PageMessageShowModel),
    ZdrOnly(PageMessageZdrOnly),
}

impl Shape for PageMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "type", at)? {
            "hello" => PageMessageHello::decode_at(value, at).map(Self::Hello),
            "cancel" => PageMessageCancel::decode_at(value, at).map(Self::Cancel),
            "addProvider" => PageMessageAddProvider::decode_at(value, at).map(Self::AddProvider),
            "editUrl" => PageMessageEditUrl::decode_at(value, at).map(Self::EditUrl),
            "editKey" => PageMessageEditKey::decode_at(value, at).map(Self::EditKey),
            "extraUsage" => PageMessageExtraUsage::decode_at(value, at).map(Self::ExtraUsage),
            "removeProvider" => {
                PageMessageRemoveProvider::decode_at(value, at).map(Self::RemoveProvider)
            }
            "reorderProviders" => {
                PageMessageReorderProviders::decode_at(value, at).map(Self::ReorderProviders)
            }
            "balance" => PageMessageBalance::decode_at(value, at).map(Self::Balance),
            "exportProviders" => {
                PageMessageExportProviders::decode_at(value, at).map(Self::ExportProviders)
            }
            "importProviders" => {
                PageMessageImportProviders::decode_at(value, at).map(Self::ImportProviders)
            }
            "browse" => PageMessageBrowse::decode_at(value, at).map(Self::Browse),
            "detail" => PageMessageDetail::decode_at(value, at).map(Self::Detail),
            "test" => PageMessageTest::decode_at(value, at).map(Self::Test),
            "cancelTest" => PageMessageCancelTest::decode_at(value, at).map(Self::CancelTest),
            "clearTest" => PageMessageClearTest::decode_at(value, at).map(Self::ClearTest),
            "usage" => PageMessageUsage::decode_at(value, at).map(Self::Usage),
            "pick" => PageMessagePick::decode_at(value, at).map(Self::Pick),
            "effort" => PageMessageEffort::decode_at(value, at).map(Self::Effort),
            "addModel" => PageMessageAddModel::decode_at(value, at).map(Self::AddModel),
            "removeModel" => PageMessageRemoveModel::decode_at(value, at).map(Self::RemoveModel),
            "showModel" => PageMessageShowModel::decode_at(value, at).map(Self::ShowModel),
            "zdrOnly" => PageMessageZdrOnly::decode_at(value, at).map(Self::ZdrOnly),
            _ => Err(shape::no_branch(at, "type")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Hello(held) => held.encode(),
            Self::Cancel(held) => held.encode(),
            Self::AddProvider(held) => held.encode(),
            Self::EditUrl(held) => held.encode(),
            Self::EditKey(held) => held.encode(),
            Self::ExtraUsage(held) => held.encode(),
            Self::RemoveProvider(held) => held.encode(),
            Self::ReorderProviders(held) => held.encode(),
            Self::Balance(held) => held.encode(),
            Self::ExportProviders(held) => held.encode(),
            Self::ImportProviders(held) => held.encode(),
            Self::Browse(held) => held.encode(),
            Self::Detail(held) => held.encode(),
            Self::Test(held) => held.encode(),
            Self::CancelTest(held) => held.encode(),
            Self::ClearTest(held) => held.encode(),
            Self::Usage(held) => held.encode(),
            Self::Pick(held) => held.encode(),
            Self::Effort(held) => held.encode(),
            Self::AddModel(held) => held.encode(),
            Self::RemoveModel(held) => held.encode(),
            Self::ShowModel(held) => held.encode(),
            Self::ZdrOnly(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageHello {
    pub version: String,
}

impl Shape for PageMessageHello {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "hello")
        })?;
        let version = shape::required(object, "version", at, shape::text)?;
        Ok(Self { version })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("hello"));
        object.insert("version", Value::from(self.version.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageCancel {
    pub id: String,
}

impl Shape for PageMessageCancel {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "cancel")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("cancel"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageAddProvider {
    pub id: String,
    pub fields: AddFields,
}

impl Shape for PageMessageAddProvider {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "addProvider")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let fields = shape::required(object, "fields", at, AddFields::decode_at)?;
        Ok(Self { id, fields })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("addProvider"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("fields", self.fields.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageEditUrl {
    pub id: String,
    pub entry: String,
    pub url: String,
}

impl Shape for PageMessageEditUrl {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "editUrl")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let url = shape::required(object, "url", at, shape::text)?;
        Ok(Self { id, entry, url })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("editUrl"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("url", Value::from(self.url.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageEditKey {
    pub id: String,
    pub entry: String,
    pub secret: String,
}

impl Shape for PageMessageEditKey {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "editKey")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let secret = shape::required(object, "secret", at, shape::text)?;
        Ok(Self { id, entry, secret })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("editKey"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("secret", Value::from(self.secret.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageExtraUsage {
    pub id: String,
    pub entry: String,
    pub on: bool,
}

impl Shape for PageMessageExtraUsage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "extraUsage")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let on = shape::required(object, "on", at, shape::flag)?;
        Ok(Self { id, entry, on })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("extraUsage"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("on", Value::Bool(self.on));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageRemoveProvider {
    pub id: String,
    pub entry: String,
}

impl Shape for PageMessageRemoveProvider {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "removeProvider")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        Ok(Self { id, entry })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("removeProvider"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageReorderProviders {
    pub id: String,
    pub entries: Vec<String>,
}

impl Shape for PageMessageReorderProviders {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "reorderProviders")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entries = shape::required(object, "entries", at, |value, at| {
            shape::list(value, at, shape::text)
        })?;
        Ok(Self { id, entries })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("reorderProviders"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert(
            "entries",
            Value::Array(
                self.entries
                    .iter()
                    .map(|held| Value::from(held.as_str()))
                    .collect(),
            ),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageBalance {
    pub id: String,
    pub entry: String,
}

impl Shape for PageMessageBalance {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "balance")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        Ok(Self { id, entry })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("balance"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageExportProviders {
    pub id: String,
}

impl Shape for PageMessageExportProviders {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "exportProviders")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("exportProviders"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageImportProviders {
    pub id: String,
    pub file: String,
}

impl Shape for PageMessageImportProviders {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "importProviders")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let file = shape::required(object, "file", at, shape::text)?;
        Ok(Self { id, file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("importProviders"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("file", Value::from(self.file.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageBrowse {
    pub id: String,
    pub entry: Option<String>,
}

impl Shape for PageMessageBrowse {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "browse")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::optional(object, "entry", at, shape::text)?;
        Ok(Self { id, entry })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("browse"));
        object.insert("id", Value::from(self.id.as_str()));
        if let Some(held) = &self.entry {
            object.insert("entry", Value::from(held.as_str()));
        }
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageDetail {
    pub id: String,
    pub entry: String,
    pub model: String,
}

impl Shape for PageMessageDetail {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "detail")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self { id, entry, model })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("detail"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageTest {
    pub id: String,
    pub entry: String,
    pub model: String,
}

impl Shape for PageMessageTest {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "test")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self { id, entry, model })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("test"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageCancelTest {
    pub id: String,
}

impl Shape for PageMessageCancelTest {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "cancelTest")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("cancelTest"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageClearTest {
    pub id: String,
}

impl Shape for PageMessageClearTest {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "clearTest")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("clearTest"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageUsage {
    pub id: String,
    pub ask: crate::shapes::usage::UsageAsk,
}

impl Shape for PageMessageUsage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "usage")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let ask = shape::required(object, "ask", at, crate::shapes::usage::UsageAsk::decode_at)?;
        Ok(Self { id, ask })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("usage"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("ask", self.ask.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessagePick {
    pub id: String,
    pub use_: String,
    pub model: String,
}

impl Shape for PageMessagePick {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "pick")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let use_ = shape::required(object, "use", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self { id, use_, model })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("pick"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("use", Value::from(self.use_.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageEffort {
    pub id: String,
    pub use_: String,
    pub effort: crate::shapes::step::Effort,
}

impl Shape for PageMessageEffort {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "effort")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let use_ = shape::required(object, "use", at, shape::text)?;
        let effort = shape::required(object, "effort", at, crate::shapes::step::Effort::decode_at)?;
        Ok(Self { id, use_, effort })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("effort"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("use", Value::from(self.use_.as_str()));
        object.insert("effort", self.effort.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageAddModel {
    pub id: String,
    pub entry: String,
    pub model: String,
}

impl Shape for PageMessageAddModel {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "addModel")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self { id, entry, model })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("addModel"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageRemoveModel {
    pub id: String,
    pub entry: String,
    pub model: String,
}

impl Shape for PageMessageRemoveModel {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "removeModel")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let model = shape::required(object, "model", at, shape::text)?;
        Ok(Self { id, entry, model })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("removeModel"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageShowModel {
    pub id: String,
    pub model: String,
    pub shown: bool,
}

impl Shape for PageMessageShowModel {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "showModel")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let model = shape::required(object, "model", at, shape::text)?;
        let shown = shape::required(object, "shown", at, shape::flag)?;
        Ok(Self { id, model, shown })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("showModel"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("model", Value::from(self.model.as_str()));
        object.insert("shown", Value::Bool(self.shown));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageMessageZdrOnly {
    pub id: String,
    pub on: bool,
}

impl Shape for PageMessageZdrOnly {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "zdrOnly")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let on = shape::required(object, "on", at, shape::flag)?;
        Ok(Self { id, on })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("zdrOnly"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("on", Value::Bool(self.on));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostMessage {
    Hello(HostMessageHello),
    Snapshot(HostMessageSnapshot),
    Done(HostMessageDone),
    Refused(HostMessageRefused),
    Failed(HostMessageFailed),
    ExportProviders(HostMessageExportProviders),
    Browse(HostMessageBrowse),
    Detail(HostMessageDetail),
    Usage(HostMessageUsage),
}

impl Shape for HostMessage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        match shape::tag(object, "type", at)? {
            "hello" => HostMessageHello::decode_at(value, at).map(Self::Hello),
            "snapshot" => HostMessageSnapshot::decode_at(value, at).map(Self::Snapshot),
            "done" => HostMessageDone::decode_at(value, at).map(Self::Done),
            "refused" => HostMessageRefused::decode_at(value, at).map(Self::Refused),
            "failed" => HostMessageFailed::decode_at(value, at).map(Self::Failed),
            "exportProviders" => {
                HostMessageExportProviders::decode_at(value, at).map(Self::ExportProviders)
            }
            "browse" => HostMessageBrowse::decode_at(value, at).map(Self::Browse),
            "detail" => HostMessageDetail::decode_at(value, at).map(Self::Detail),
            "usage" => HostMessageUsage::decode_at(value, at).map(Self::Usage),
            _ => Err(shape::no_branch(at, "type")),
        }
    }

    fn encode(&self) -> Value {
        match self {
            Self::Hello(held) => held.encode(),
            Self::Snapshot(held) => held.encode(),
            Self::Done(held) => held.encode(),
            Self::Refused(held) => held.encode(),
            Self::Failed(held) => held.encode(),
            Self::ExportProviders(held) => held.encode(),
            Self::Browse(held) => held.encode(),
            Self::Detail(held) => held.encode(),
            Self::Usage(held) => held.encode(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageHello {
    pub version: String,
}

impl Shape for HostMessageHello {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "hello")
        })?;
        let version = shape::required(object, "version", at, shape::text)?;
        Ok(Self { version })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("hello"));
        object.insert("version", Value::from(self.version.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageSnapshot {
    pub snapshot: SettingsSnapshot,
}

impl Shape for HostMessageSnapshot {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "snapshot")
        })?;
        let snapshot = shape::required(object, "snapshot", at, SettingsSnapshot::decode_at)?;
        Ok(Self { snapshot })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("snapshot"));
        object.insert("snapshot", self.snapshot.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageDone {
    pub id: String,
}

impl Shape for HostMessageDone {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "done")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        Ok(Self { id })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("done"));
        object.insert("id", Value::from(self.id.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageRefused {
    pub id: String,
    pub code: RefusalCode,
}

impl Shape for HostMessageRefused {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "refused")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let code = shape::required(object, "code", at, RefusalCode::decode_at)?;
        Ok(Self { id, code })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("refused"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("code", self.code.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageFailed {
    pub id: String,
    pub code: FailureCode,
}

impl Shape for HostMessageFailed {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "failed")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let code = shape::required(object, "code", at, FailureCode::decode_at)?;
        Ok(Self { id, code })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("failed"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("code", self.code.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageExportProviders {
    pub id: String,
    pub file: String,
}

impl Shape for HostMessageExportProviders {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "exportProviders")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let file = shape::required(object, "file", at, shape::text)?;
        Ok(Self { id, file })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("exportProviders"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("file", Value::from(self.file.as_str()));
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageBrowse {
    pub id: String,
    pub entry: String,
    pub models: Vec<crate::shapes::model::BrowseModel>,
}

impl Shape for HostMessageBrowse {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "browse")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let entry = shape::required(object, "entry", at, shape::text)?;
        let models = shape::required(object, "models", at, |value, at| {
            shape::list(value, at, crate::shapes::model::BrowseModel::decode_at)
        })?;
        Ok(Self { id, entry, models })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("browse"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("entry", Value::from(self.entry.as_str()));
        object.insert(
            "models",
            Value::Array(self.models.iter().map(|held| held.encode()).collect()),
        );
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageDetail {
    pub id: String,
    pub detail: crate::shapes::model::BrowseDetail,
}

impl Shape for HostMessageDetail {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "detail")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let detail = shape::required(
            object,
            "detail",
            at,
            crate::shapes::model::BrowseDetail::decode_at,
        )?;
        Ok(Self { id, detail })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("detail"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("detail", self.detail.encode());
        Value::Object(object)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostMessageUsage {
    pub id: String,
    pub usage: crate::shapes::usage::UsageView,
}

impl Shape for HostMessageUsage {
    fn decode_at(value: &Value, at: &mut Path) -> Result<Self, Refused> {
        let object = shape::object(value, at)?;
        shape::required(object, "type", at, |value, at| {
            shape::is_text(value, at, "usage")
        })?;
        let id = shape::required(object, "id", at, |value, at| {
            shape::text_within(value, at, Some(1), None)
        })?;
        let usage = shape::required(
            object,
            "usage",
            at,
            crate::shapes::usage::UsageView::decode_at,
        )?;
        Ok(Self { id, usage })
    }

    fn encode(&self) -> Value {
        let mut object = Object::new();
        object.insert("type", Value::from("usage"));
        object.insert("id", Value::from(self.id.as_str()));
        object.insert("usage", self.usage.encode());
        Value::Object(object)
    }
}

/// Decodes then encodes a named shape.
pub fn normalize(shape: &str, value: &Value) -> Option<Result<Value, Refused>> {
    let at = &mut Path::new();
    Some(match shape {
        "RefusalCode" => RefusalCode::decode_at(value, at).map(|held| held.encode()),
        "FailureCode" => FailureCode::decode_at(value, at).map(|held| held.encode()),
        "ModelPick" => ModelPick::decode_at(value, at).map(|held| held.encode()),
        "ModelOption" => ModelOption::decode_at(value, at).map(|held| held.encode()),
        "UseView" => UseView::decode_at(value, at).map(|held| held.encode()),
        "TableRow" => TableRow::decode_at(value, at).map(|held| held.encode()),
        "TableGroup" => TableGroup::decode_at(value, at).map(|held| held.encode()),
        "ModelsView" => ModelsView::decode_at(value, at).map(|held| held.encode()),
        "Check" => Check::decode_at(value, at).map(|held| held.encode()),
        "TestVerdict" => TestVerdict::decode_at(value, at).map(|held| held.encode()),
        "RecordView" => RecordView::decode_at(value, at).map(|held| held.encode()),
        "CheckState" => CheckState::decode_at(value, at).map(|held| held.encode()),
        "TestOutcome" => TestOutcome::decode_at(value, at).map(|held| held.encode()),
        "TestView" => TestView::decode_at(value, at).map(|held| held.encode()),
        "SettingsSnapshot" => SettingsSnapshot::decode_at(value, at).map(|held| held.encode()),
        "AddFields" => AddFields::decode_at(value, at).map(|held| held.encode()),
        "PageMessage" => PageMessage::decode_at(value, at).map(|held| held.encode()),
        "HostMessage" => HostMessage::decode_at(value, at).map(|held| held.encode()),
        _ => return None,
    })
}
