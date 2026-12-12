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

/// `estimated`: some cost came from token counts.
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

/// What ends a run without a result.
#[derive(Debug, Clone, PartialEq)]
pub enum TestError {
    /// A run-owned notice.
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

/// A conversation's tools.
pub trait TalkTools: Send + Sync {
    fn listings(&self) -> Vec<ToolListing>;
    fn call(&self, call: &ToolCall, cancel: &CancelToken) -> BoxFuture<'static, ToolAnswer>;
}

/// Fresh per call; no run or grant.
pub type MakeTools = Arc<dyn Fn() -> Result<Arc<dyn TalkTools>, TestError> + Send + Sync>;

/// The tester's tools, as production parses and refuses them.
#[derive(Clone)]
pub struct TesterTools {
    pub tools: MakeTools,
    /// The note tool's name, as the checks match it.
    pub note_tool: String,
    /// The ratio tool's name, as the Tool+ prompt names it.
    pub ratio_tool: String,
}

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

pub type Progress = Arc<dyn Fn(&TestState) + Send + Sync>;

#[derive(Clone)]
pub struct ModelTestDeps {
    /// The entry tested on; its steps' producer.
    pub incarnation: Arc<Incarnation>,
    /// Its codecs serve the test.
    pub kind: Arc<dyn ProviderKind>,
    /// What the entry's route was made with.
    pub deps: KindDeps,
    pub transport: Arc<Transport>,
    pub tester: Arc<dyn Tester>,
    pub tools: TesterTools,
    pub now: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub ids: Arc<dyn Ids + Send + Sync>,
    pub log: Option<Log>,
    /// Retry waits and every deadline.
    pub scheduler: Arc<dyn Scheduler>,
    /// Deadlines; tests shorten them.
    pub turn_ms: Option<i64>,
    pub schema_ms: Option<i64>,
    /// Records each request for the Usage section.
    pub meter: Option<Arc<dyn Meter>>,
}

#[derive(Clone, Default)]
pub struct ModelTestRun {
    /// A cancel ends the run as cancelled; nothing is recorded.
    pub cancel: CancelToken,
    pub progress: Option<Progress>,
    /// Marks partial checks; do not store these records.
    pub only: Option<Vec<Check>>,
    /// Runs per check.
    pub runs: Option<u64>,
}
