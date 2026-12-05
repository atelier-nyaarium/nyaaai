//! What a tool host is given: tools, mounts, and its consumer's ports.

use std::error::Error;
use std::future::ready;
use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Record, Value};
use nyaaai_contract::shapes::conversation::ToolListing;
use nyaaai_contract::shapes::thread::{CallEffect, Slots};
use nyaaai_contract::shapes::tool::{ToolDescriptor, ToolFailure, ToolOutcome};

pub use super::host::Next;

////////////////////////////////
//  Interfaces & Types

/// What a handler or a port throws.
pub type Thrown = Box<dyn Error + Send + Sync>;

/// What a handler is given beside its input.
pub struct Invocation<C> {
    /// Names the call to its caller.
    pub id: String,
    /// Ends at a cancel.
    pub cancel: CancelToken,
    pub context: C,
    /// Characters the answer may fill.
    pub room: Option<u64>,
    /// A read run again after a compaction.
    pub restores: bool,
}

/// A handler's answer: a value, or a failure it expected. An error is a crash.
#[derive(Debug, Clone, PartialEq)]
pub enum Ran {
    Value {
        value: Value,
        effect: Option<CallEffect>,
        note: Option<String>,
        slots: Option<Slots>,
    },
    Failure {
        error: ToolFailure,
        effect: Option<CallEffect>,
        slots: Option<Slots>,
    },
}

/// A check the schema subset cannot hold.
#[derive(Clone)]
pub struct Rule {
    /// Fixed; the model reads it.
    pub message: String,
    pub holds: Arc<dyn Fn(&Value) -> bool + Send + Sync>,
}

/// A descriptor less `source`, which comes from the mount.
#[derive(Debug, Clone, PartialEq)]
pub struct Declared {
    pub listing: ToolListing,
    /// JSON Schema; a handler's value is checked against it.
    pub output_schema: Record<Value>,
    /// Lands no write.
    pub read_only: Option<()>,
    /// The consumer's; read at its edge.
    pub slots: Option<Slots>,
}

pub trait Tool<C>: Send + Sync {
    fn descriptor(&self) -> &Declared;

    fn rules(&self) -> &[Rule] {
        &[]
    }

    fn run(&self, input: Value, call: Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>>;
}

pub struct Mount<C> {
    pub source: String,
    pub tools: Vec<Arc<dyn Tool<C>>>,
    /// Listings the engine answers itself.
    pub answered: Vec<ToolListing>,
    /// Refuses a tool that may write.
    pub read_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountCode {
    Duplicate,
    BadName,
    BadInputSchema,
    BadOutputSchema,
    NotReadOnly,
    /// `restores` or `pinned` on a tool that may write.
    RestoresWrite,
    /// A handler on a tool the engine answers.
    EngineAnswers,
    /// No handler, and no trait the engine answers.
    NoHandler,
    /// More than one trait the engine answers.
    ManyTraits,
}

impl MountCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Duplicate => "duplicate",
            Self::BadName => "badName",
            Self::BadInputSchema => "badInputSchema",
            Self::BadOutputSchema => "badOutputSchema",
            Self::NotReadOnly => "notReadOnly",
            Self::RestoresWrite => "restoresWrite",
            Self::EngineAnswers => "engineAnswers",
            Self::NoHandler => "noHandler",
            Self::ManyTraits => "manyTraits",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MountProblem {
    pub tool: String,
    pub code: MountCode,
    /// Of a schema.
    pub issues: Option<Vec<String>>,
}

/// A call as a door hands it over. `K` is the door's own name for who calls.
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope<K> {
    pub caller: K,
    /// Names the call to its caller.
    pub id: String,
    pub tool: String,
    /// Parsed JSON.
    pub input: Value,
    pub restores: bool,
    pub room: Option<u64>,
    /// Fingerprint of the tool as the caller was shown it; one that differs is refused.
    pub expects: Option<String>,
}

/// Runs once, when the call settled or its future was dropped.
pub type Release = Box<dyn FnOnce() + Send>;

pub struct Bound<C> {
    pub context: C,
    /// Ends when the caller's work does; joined with the door's.
    pub cancel: Option<CancelToken>,
    pub release: Option<Release>,
}

pub enum Resolved<C> {
    Bound(Bound<C>),
    Refused(ToolFailure),
}

pub struct Admission<'a, K, C> {
    pub envelope: &'a Envelope<K>,
    pub descriptor: &'a ToolDescriptor,
    pub context: &'a C,
}

pub struct Admitted<K, C> {
    pub envelope: Envelope<K>,
    pub descriptor: ToolDescriptor,
    pub context: C,
    /// Checked.
    pub input: Value,
    pub cancel: CancelToken,
}

/// A call that ended; what it never reached is absent.
pub struct Settled<K, C> {
    pub envelope: Envelope<K>,
    pub descriptor: Option<ToolDescriptor>,
    pub context: Option<C>,
}

/// The consumer's part in every call. An error from one answers `hostFailed`.
pub trait HostPorts<K, C>: Send + Sync
where
    K: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    /// Who calls, and with what.
    fn resolve(&self, envelope: &Envelope<K>) -> BoxFuture<'static, Result<Resolved<C>, Thrown>>;

    /// Before any input is read.
    fn admit(
        &self,
        _call: &Admission<'_, K, C>,
    ) -> BoxFuture<'static, Result<Option<ToolFailure>, Thrown>> {
        Box::pin(ready(Ok(None)))
    }

    /// May refuse, rewrite the input, call `next` any number of times, and change the outcome.
    fn around(
        &self,
        _call: Admitted<K, C>,
        next: Next<C>,
    ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
        Box::pin(async move { Ok(next.run(None, None).await) })
    }

    /// Sees every outcome, last.
    fn settled(
        &self,
        _call: &Settled<K, C>,
        outcome: ToolOutcome,
    ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
        Box::pin(ready(Ok(outcome)))
    }
}

pub struct HostOptions<K, C>
where
    K: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    pub ports: Arc<dyn HostPorts<K, C>>,
    /// UTF-8 bytes of one call's strings and keys.
    pub max_input_bytes: Option<usize>,
    /// Told after the mounts changed.
    pub on_change: Option<Arc<dyn Fn() + Send + Sync>>,
}
