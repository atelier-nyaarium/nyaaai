//! Model test result types.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolCall, ToolListing};
use nyaaai_contract::shapes::health::Notice;
use nyaaai_contract::shapes::model::{ModelStatus, TestRecord};
use nyaaai_contract::shapes::settings::{Check, TestViewChecks};
use nyaaai_contract::time::Scheduler;

use crate::provider::incarnation::Incarnation;
use crate::provider::kind::{KindDeps, ProviderKind, Tester};
use crate::transport::Transport;
use crate::usage::meter::Meter;

////////////////////////////////
//  Interfaces & Types

/// Token-derived cost estimate.
#[derive(Debug, Clone, PartialEq)]
pub struct TestState {
    pub checks: TestViewChecks,
    pub current: Option<Check>,
    pub spent: f64,
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelTestResult {
    Completed(TestRecord),
    Cancelled,
    Unavailable(ModelStatus),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TestError {
    Notice(Box<Notice>),
    Message(String),
}

impl Display for TestError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Notice(notice) => formatter.write_str(
                notice
                    .message
                    .as_deref()
                    .unwrap_or_else(|| notice.kind.as_str()),
            ),
            Self::Message(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for TestError {}

impl From<String> for TestError {
    fn from(message: String) -> Self {
        Self::Message(message)
    }
}

/// Conversation tool interface.
pub trait TalkTools: Send + Sync {
    fn listings(&self) -> Vec<ToolListing>;
    fn call(&self, call: &ToolCall, cancel: &CancelToken) -> BoxFuture<'static, ToolAnswer>;
}

/// Fresh tools per call.
pub type MakeTools = Arc<dyn Fn() -> Result<Arc<dyn TalkTools>, TestError> + Send + Sync>;

/// Production-parsed tester tools.
#[derive(Clone)]
pub struct TesterTools {
    pub tools: MakeTools,
    pub note_tool: String,
    pub ratio_tool: String,
}

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

pub type Progress = Arc<dyn Fn(&TestState) + Send + Sync>;

#[derive(Clone)]
pub struct ModelTestDeps {
    /// Tested entry incarnation.
    pub incarnation: Arc<Incarnation>,
    pub kind: Arc<dyn ProviderKind>,
    pub deps: KindDeps,
    pub transport: Arc<Transport>,
    pub tester: Arc<dyn Tester>,
    pub tools: TesterTools,
    pub now: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub ids: Arc<dyn Ids + Send + Sync>,
    pub log: Option<Log>,
    /// Retry and deadline scheduler.
    pub scheduler: Arc<dyn Scheduler>,
    /// Test deadline overrides.
    pub turn_ms: Option<i64>,
    pub schema_ms: Option<i64>,
    /// Usage metering.
    pub meter: Option<Arc<dyn Meter>>,
}

#[derive(Clone, Default)]
pub struct ModelTestRun {
    /// Cancellation records nothing.
    pub cancel: CancelToken,
    pub progress: Option<Progress>,
    /// Do not store partial results.
    pub only: Option<Vec<Check>>,
    pub runs: Option<u64>,
}
