//! Requests and notices as JSON lines over a child's pipes.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyaaai_contract::json::{Object, Value, parse_json, stringify_json};
use nyaaai_contract::text::Utf8Decoder;
use nyaaai_process::env::Env;
use nyaaai_process::spawn::{Exit, LaunchSpec, Launched, Signal, Stdin, launch};
use nyaaai_process::spool::{Sink, Stream};
use nyaaai_process::threads::{Answer, lock};

use crate::handoff_reader::row_of;

/// What one line of a peer means.
pub enum RpcLine {
    Answer {
        id: f64,
        result: Value,
    },
    Refused {
        id: f64,
        message: String,
        code: Option<f64>,
    },
    Notice {
        method: String,
        params: Value,
    },
    /// The peer asks; `id` goes back as it came.
    Request {
        id: RpcId,
        method: String,
        params: Value,
    },
    Other,
}

pub enum RpcId {
    Text(String),
    Number(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RpcFailureKind {
    Refused,
    Timeout,
    Closed,
}

impl RpcFailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refused => "refused",
            Self::Timeout => "timeout",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcFailure {
    pub kind: RpcFailureKind,
    pub message: String,
    pub code: Option<f64>,
}

/// A peer's request as the caller writes it.
pub struct RpcSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: Env,
    pub lifeline: bool,
}

/// A child that speaks JSON lines on its standard streams.
pub struct RpcPeer {
    state: Arc<State>,
}

/// The code of a method the host does not serve.
const METHOD_NOT_FOUND: f64 = -32601.0;

const UNSERVED: &str = "The host serves no requests.";

pub const RPC_TIMEOUT_MS: u64 = 60_000;

const CLOSED: &str = "The peer exited.";

type Waiter = Arc<Answer<Result<Value, RpcFailure>>>;

struct Inner {
    pending: BTreeMap<u64, Waiter>,
    notices: Vec<(String, Value)>,
    awaited: BTreeMap<String, VecDeque<Waiter>>,
    next_id: u64,
    closed: bool,
}

struct State {
    inner: Mutex<Inner>,
    rest: Mutex<String>,
    decoder: Mutex<Utf8Decoder>,
    child: Mutex<Option<Arc<Launched>>>,
}

struct RpcSink {
    state: Arc<State>,
}

fn closed_failure() -> RpcFailure {
    RpcFailure {
        kind: RpcFailureKind::Closed,
        message: CLOSED.to_owned(),
        code: None,
    }
}

fn timeout_failure(method: &str) -> RpcFailure {
    RpcFailure {
        kind: RpcFailureKind::Timeout,
        message: format!("Timed out: {method}"),
        code: None,
    }
}

fn safe_integer(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0
}

fn line(message: Object) -> String {
    let mut object = Object::new();
    object.insert("jsonrpc", Value::from("2.0"));
    for (key, value) in message.iter() {
        object.insert(key, value.clone());
    }
    format!("{}\n", stringify_json(&Value::Object(object)))
}

pub fn rpc_request(id: f64, method: &str, params: Value) -> String {
    let mut message = Object::new();
    message.insert("id", Value::Number(id));
    message.insert("method", Value::from(method));
    message.insert("params", params);
    line(message)
}

pub fn rpc_notice(method: &str, params: Value) -> String {
    let mut message = Object::new();
    message.insert("method", Value::from(method));
    message.insert("params", params);
    line(message)
}

/// The answer to a request of the peer's.
pub fn rpc_refusal(id: &RpcId) -> String {
    let mut error = Object::new();
    error.insert("code", Value::Number(METHOD_NOT_FOUND));
    error.insert("message", Value::from(UNSERVED));
    let mut message = Object::new();
    message.insert(
        "id",
        match id {
            RpcId::Text(held) => Value::from(held.as_str()),
            RpcId::Number(held) => Value::Number(*held),
        },
    );
    message.insert("error", Value::Object(error));
    line(message)
}

/// Whole lines of what came so far, and the rest.
pub struct RpcLines {
    pub lines: Vec<String>,
    pub rest: String,
}

pub fn rpc_lines(held: &str, chunk: &str) -> RpcLines {
    let mut lines: Vec<String> = format!("{held}{chunk}")
        .split('\n')
        .map(str::to_owned)
        .collect();
    let rest = lines.pop().unwrap_or_default();
    RpcLines { lines, rest }
}

/// An answer's id is a whole number, never text read as one.
pub fn rpc_line(text: &str) -> RpcLine {
    let parsed = parse_json(text);
    let Some(row) = row_of(parsed.as_ref()) else {
        return RpcLine::Other;
    };
    let id = row.get("id");
    if let Some(method) = row.get("method").and_then(Value::as_str) {
        let params = row.get("params").cloned().unwrap_or(Value::Null);
        return match id {
            Some(Value::String(held)) => RpcLine::Request {
                id: RpcId::Text(held.clone()),
                method: method.to_owned(),
                params,
            },
            Some(Value::Number(held)) => RpcLine::Request {
                id: RpcId::Number(*held),
                method: method.to_owned(),
                params,
            },
            _ => RpcLine::Notice {
                method: method.to_owned(),
                params,
            },
        };
    }
    let Some(id) = id.and_then(Value::as_f64) else {
        return RpcLine::Other;
    };
    if !safe_integer(id) {
        return RpcLine::Other;
    }
    let Some(error) = row_of(row.get("error")) else {
        return RpcLine::Answer {
            id,
            result: row.get("result").cloned().unwrap_or(Value::Null),
        };
    };
    RpcLine::Refused {
        id,
        message: error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        code: error.get("code").and_then(Value::as_f64),
    }
}

impl State {
    fn write(&self, bytes: &[u8]) -> bool {
        let child = lock(&self.child);
        child.as_ref().is_some_and(|child| child.write(bytes))
    }

    fn on_exit(&self) {
        let waiters: Vec<Waiter> = {
            let mut inner = lock(&self.inner);
            inner.closed = true;
            let pending = std::mem::take(&mut inner.pending);
            let awaited = std::mem::take(&mut inner.awaited);
            pending
                .into_values()
                .chain(awaited.into_values().flatten())
                .collect()
        };
        for waiter in waiters {
            waiter.set(Err(closed_failure()));
        }
    }

    fn took(&self, read: RpcLine) {
        match read {
            RpcLine::Request { id, .. } => {
                let _ = self.write(rpc_refusal(&id).as_bytes());
            }
            RpcLine::Notice { method, params } => {
                // Held under the one lock a waiter registers under, so none misses it.
                let mut inner = lock(&self.inner);
                let waiter = inner
                    .awaited
                    .get_mut(&method)
                    .and_then(|held| held.pop_front());
                match waiter {
                    Some(waiter) => waiter.set(Ok(params)),
                    None => inner.notices.push((method, params)),
                }
            }
            RpcLine::Answer { id, result } => {
                let key = (id >= 0.0 && safe_integer(id)).then_some(id as u64);
                let waiter = key.and_then(|id| lock(&self.inner).pending.remove(&id));
                if let Some(waiter) = waiter {
                    waiter.set(Ok(result));
                }
            }
            RpcLine::Refused { id, message, code } => {
                let key = (id >= 0.0 && safe_integer(id)).then_some(id as u64);
                let waiter = key.and_then(|id| lock(&self.inner).pending.remove(&id));
                if let Some(waiter) = waiter {
                    waiter.set(Err(RpcFailure {
                        kind: RpcFailureKind::Refused,
                        message,
                        code,
                    }));
                }
            }
            RpcLine::Other => {}
        }
    }
}

impl Sink for RpcSink {
    fn push(&self, stream: Stream, bytes: &[u8]) {
        if stream != Stream::Out {
            return;
        }
        let text = {
            let mut decoder = lock(&self.state.decoder);
            decoder.push(bytes)
        };
        let split = {
            let rest = lock(&self.state.rest);
            rpc_lines(&rest, &text)
        };
        *lock(&self.state.rest) = split.rest;
        for text in split.lines {
            self.state.took(rpc_line(&text));
        }
    }

    fn finish(&self, _stream: Stream) {}
}

impl RpcPeer {
    pub fn call(
        &self,
        method: &str,
        params: Value,
        timeout_ms: Option<u64>,
    ) -> Result<Value, RpcFailure> {
        let timeout = timeout_ms.unwrap_or(RPC_TIMEOUT_MS);
        let (id, answer) = {
            let mut inner = lock(&self.state.inner);
            if inner.closed {
                return Err(closed_failure());
            }
            let id = inner.next_id;
            inner.next_id += 1;
            let answer = Answer::new();
            inner.pending.insert(id, Arc::clone(&answer));
            (id, answer)
        };
        if !self
            .state
            .write(rpc_request(id as f64, method, params).as_bytes())
        {
            lock(&self.state.inner).pending.remove(&id);
            return Err(closed_failure());
        }
        match answer.wait_for(Duration::from_millis(timeout)) {
            Some(result) => result,
            None => {
                lock(&self.state.inner).pending.remove(&id);
                // One that landed as the deadline passed.
                answer.get().unwrap_or_else(|| Err(timeout_failure(method)))
            }
        }
    }

    pub fn notify(&self, method: &str, params: Value) {
        let _ = self.state.write(rpc_notice(method, params).as_bytes());
    }

    pub fn notice(&self, method: &str, timeout_ms: Option<u64>) -> Result<Value, RpcFailure> {
        let timeout = timeout_ms.unwrap_or(RPC_TIMEOUT_MS);
        let answer = Answer::new();
        {
            let mut inner = lock(&self.state.inner);
            let at = inner.notices.iter().position(|(held, _)| held == method);
            if let Some(at) = at {
                return Ok(inner.notices.remove(at).1);
            }
            if inner.closed {
                return Err(closed_failure());
            }
            inner
                .awaited
                .entry(method.to_owned())
                .or_default()
                .push_back(Arc::clone(&answer));
        }
        match answer.wait_for(Duration::from_millis(timeout)) {
            Some(result) => result,
            None => {
                let mut inner = lock(&self.state.inner);
                if let Some(held) = inner.awaited.get_mut(method) {
                    held.retain(|waiter| !Arc::ptr_eq(waiter, &answer));
                    if held.is_empty() {
                        inner.awaited.remove(method);
                    }
                }
                drop(inner);
                // One that landed as the deadline passed.
                answer.get().unwrap_or_else(|| Err(timeout_failure(method)))
            }
        }
    }

    pub fn close(&self) {
        let child = lock(&self.state.child).clone();
        if let Some(child) = child {
            child.close_input();
            child.signal(Signal::Kill);
            let _ = child.exit().wait();
        }
    }
}

/// Launches the peer. Its error output is discarded. A request of its own is refused.
pub fn rpc_peer(spec: RpcSpec) -> RpcPeer {
    let state = Arc::new(State {
        inner: Mutex::new(Inner {
            pending: BTreeMap::new(),
            notices: Vec::new(),
            awaited: BTreeMap::new(),
            next_id: 1,
            closed: false,
        }),
        rest: Mutex::new(String::new()),
        decoder: Mutex::new(Utf8Decoder::new()),
        child: Mutex::new(None),
    });
    let sink = Arc::new(RpcSink {
        state: Arc::clone(&state),
    });
    let child = launch(LaunchSpec {
        program: spec.program,
        args: spec.args,
        cwd: spec.cwd,
        env: spec.env,
        stdin: Stdin::Pipe,
        lifeline: spec.lifeline,
        sink: Some(sink),
    });
    let exit = child.exited().0;
    *lock(&state.child) = Some(Arc::new(child));
    let watcher = Arc::clone(&state);
    std::thread::spawn(move || {
        let _: Exit = exit.wait();
        watcher.on_exit();
    });
    RpcPeer { state }
}
