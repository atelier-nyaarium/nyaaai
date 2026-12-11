//! One sitting with `codex app-server`.

use std::sync::Arc;

use nyaaai_contract::cancel::CancelListener;
use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::shapes::sessions::SessionRefusal;

use crate::cli_run::unless_cancelled;
use crate::cli_sessions::{Failure, SessionContext, refusal};
use crate::rpc::{RpcFailure, RpcFailureKind, RpcPeer, RpcSpec, rpc_peer};

/// The calls a store makes. Each answers a `Failure`.
pub trait CodexSitting {
    fn call(&self, method: &str, params: Value) -> Result<Value, Failure>;
    /// The oldest notice of that method not yet taken. Nothing when none comes in `wait_ms`.
    fn notice(&self, method: &str, wait_ms: u64) -> Result<Option<Value>, Failure>;
}

const NAME: &str = "Codex";

/// Who greets the server.
const CLIENT_NAME: &str = "nyaaai";
const CLIENT_VERSION: &str = "0";

fn refusal_of(error: RpcFailure) -> Failure {
    if error.kind == RpcFailureKind::Refused {
        refusal(
            SessionRefusal::CliRefused,
            format!("{NAME} refused: {}", error.message),
        )
    } else {
        refusal(
            SessionRefusal::Failed,
            format!("{NAME}'s app server did not answer. {}", error.message),
        )
    }
}

pub struct PeerSitting {
    peer: Arc<RpcPeer>,
    timeout_ms: Option<u64>,
}

/// A sitting over a peer.
pub fn sitting_of(peer: Arc<RpcPeer>, timeout_ms: Option<u64>) -> PeerSitting {
    PeerSitting { peer, timeout_ms }
}

impl CodexSitting for PeerSitting {
    fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.peer
            .call(method, params, self.timeout_ms)
            .map_err(refusal_of)
    }

    fn notice(&self, method: &str, wait_ms: u64) -> Result<Option<Value>, Failure> {
        match self.peer.notice(method, Some(wait_ms)) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.kind == RpcFailureKind::Timeout => Ok(None),
            Err(error) => Err(refusal_of(error)),
        }
    }
}

/// Ends the peer when it goes, however it goes.
struct CloseOnDrop(Arc<RpcPeer>);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// Starts the server, greets it, runs `work` and ends it. The experimental calls are on: a store's are among them.
pub fn codex_sitting<T>(
    program: &str,
    context: &SessionContext,
    work: impl FnOnce(&dyn CodexSitting) -> Result<T, Failure>,
) -> Result<T, Failure> {
    unless_cancelled(context.cancel.as_ref())?;
    let peer = Arc::new(rpc_peer(RpcSpec {
        program: program.to_owned(),
        args: vec!["app-server".to_owned()],
        cwd: context.home.clone(),
        env: context.env.clone(),
        // Windows holds a tree only through the consumer's launcher.
        lifeline: !cfg!(windows),
    }));
    let _guard = CloseOnDrop(Arc::clone(&peer));
    let stopped: CancelListener = {
        let peer = Arc::clone(&peer);
        Arc::new(move || {
            // The close waits for the child, so it is not the caller's thread that does it.
            let peer = Arc::clone(&peer);
            std::thread::spawn(move || peer.close());
        })
    };
    if let Some(cancel) = &context.cancel {
        cancel.on_cancel(&stopped);
        // A cancel between the first check and the listener installs none.
        if cancel.is_cancelled() {
            peer.close();
        }
    }
    let sitting = sitting_of(Arc::clone(&peer), context.timeout_ms);
    let made = (|| {
        let mut client = Object::new();
        client.insert("name", Value::from(CLIENT_NAME));
        client.insert("version", Value::from(CLIENT_VERSION));
        let mut capabilities = Object::new();
        capabilities.insert("experimentalApi", Value::Bool(true));
        let mut params = Object::new();
        params.insert("clientInfo", Value::Object(client));
        params.insert("capabilities", Value::Object(capabilities));
        sitting.call("initialize", Value::Object(params))?;
        peer.notify("initialized", Value::Null);
        work(&sitting)
    })();
    if context
        .cancel
        .as_ref()
        .is_some_and(nyaaai_contract::cancel::CancelToken::is_cancelled)
    {
        unless_cancelled(context.cancel.as_ref())?;
    }
    made
}
