//! A tool that answers from a script, for tests.

use std::collections::VecDeque;
use std::future::ready;
use std::sync::{Arc, Mutex};

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;

use super::tool::{Declared, Invocation, Ran, Thrown, Tool};
use crate::prompts::no_scripted_answer;

////////////////////////////////
//  Interfaces & Types

/// One call's answer; `Throws` is a crash with that message.
#[derive(Debug, Clone, PartialEq)]
pub enum Scripted {
    Ran(Box<Ran>),
    Throws(String),
}

/// Shared, so a script outlives a remount.
pub type Script = Arc<Mutex<VecDeque<Scripted>>>;

/// Told each call before it answers.
pub type Seen<C> = Arc<dyn Fn(&Value, &Invocation<C>) + Send + Sync>;

struct ScriptedTool<C> {
    descriptor: Declared,
    script: Script,
    seen: Option<Seen<C>>,
}

////////////////////////////////
//  Functions & Helpers

impl<C> Tool<C> for ScriptedTool<C> {
    fn descriptor(&self) -> &Declared {
        &self.descriptor
    }

    fn run(&self, input: Value, call: Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        if let Some(seen) = &self.seen {
            seen(&input, &call);
        }
        let next = self
            .script
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pop_front();
        let answer = match next {
            None => Err(no_scripted_answer(&self.descriptor.listing.name).into()),
            Some(Scripted::Throws(message)) => Err(message.into()),
            Some(Scripted::Ran(ran)) => Ok(*ran),
        };
        Box::pin(ready(answer))
    }
}

/// Takes its answers off the front of `script`, then crashes.
pub fn scripted_tool<C: 'static>(
    descriptor: Declared,
    script: Script,
    seen: Option<Seen<C>>,
) -> Arc<dyn Tool<C>> {
    Arc::new(ScriptedTool {
        descriptor,
        script,
        seen,
    })
}
