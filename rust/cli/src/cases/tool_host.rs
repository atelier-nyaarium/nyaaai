use std::future::{poll_fn, ready};
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::Poll;

use nyaaai_agentic::conversation::tools::shape_of;
use nyaaai_agentic::tools::host::{NextCall, ToolHost, Unmount};
use nyaaai_agentic::tools::render::rendered;
use nyaaai_agentic::tools::scripted::{Scripted, Seen, scripted_tool};
use nyaaai_agentic::tools::tool::{
    Admission, Admitted, Bound, Declared, Envelope, HostOptions, HostPorts, Invocation, Mount,
    Next, Ran, Resolved, Rule, Settled, Thrown, Tool,
};
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Value;
use nyaaai_contract::shapes::thread::CallEffect;
use nyaaai_contract::shapes::tool::{ToolDescriptor, ToolFailure, ToolOutcome};
use nyaaai_testkit::cases::{Outcome, block_on, failed};
use nyaaai_testkit::tree::{dumped, plant};
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;

/// What the ports saw of the call that runs.
#[derive(Default)]
struct State {
    script: Option<ToolHostPorts>,
    ports: Vec<ToolHostAnswerPortsItem>,
    runs: Vec<ToolHostRun>,
    kept: Option<Next<()>>,
}

type Shared = Arc<Mutex<State>>;

/// Each mount's handle, by its place; none where it was refused.
type Unmounts = Arc<Mutex<Vec<Option<Unmount>>>>;

struct Ports(Shared, Unmounts);

/// A scripted tool with rules.
struct Ruled {
    inner: Arc<dyn Tool<()>>,
    rules: Vec<Rule>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Logs the port, and hands back the call's script.
fn logged(shared: &Shared, port: ToolHostAnswerPortsItem) -> Option<ToolHostPorts> {
    let mut state = locked(shared);
    state.ports.push(port);
    state.script.clone()
}

fn scripted_of(answer: &ToolHostScripted) -> Scripted {
    let ran = match answer.clone() {
        ToolHostScripted::Throw(held) => return Scripted::Throws(held.message),
        ToolHostScripted::Failure(held) => Ran::Failure {
            error: held.error,
            effect: held.effect,
            slots: held.slots,
        },
        ToolHostScripted::Value(held) => Ran::Value {
            value: held.value,
            effect: held.effect,
            note: held.note,
            slots: held.slots,
        },
    };
    Scripted::Ran(Box::new(ran))
}

/// Empties the outcome's write where it lies, and drops it.
fn wiped(mut outcome: ToolOutcome) -> ToolOutcome {
    if let Some(CallEffect::Written(written)) = &mut outcome.effect {
        written.files.clear();
    }
    outcome.effect = None;
    outcome
}

/// Every outcome, in the order they were started.
async fn joined(mut calls: Vec<NextCall>) -> Vec<ToolOutcome> {
    let mut outcomes: Vec<Option<ToolOutcome>> = calls.iter().map(|_| None).collect();
    poll_fn(|cx| {
        let mut done = true;
        for (call, slot) in calls.iter_mut().zip(outcomes.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            match Pin::new(call).poll(cx) {
                Poll::Ready(outcome) => *slot = Some(outcome),
                Poll::Pending => done = false,
            }
        }
        if done { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    outcomes.into_iter().flatten().collect()
}

impl Tool<()> for Ruled {
    fn descriptor(&self) -> &Declared {
        self.inner.descriptor()
    }

    fn rules(&self) -> &[Rule] {
        &self.rules
    }

    fn run(&self, input: Value, call: Invocation<()>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        self.inner.run(input, call)
    }
}

impl HostPorts<String, ()> for Ports {
    fn resolve(
        &self,
        _envelope: &Envelope<String>,
    ) -> BoxFuture<'static, Result<Resolved<()>, Thrown>> {
        let shared = Arc::clone(&self.0);
        let held =
            logged(&shared, ToolHostAnswerPortsItem::Resolve).and_then(|ports| ports.resolve);
        let answer = match held {
            Some(ToolHostPortsResolve::Throw(held)) => Err(held.message.into()),
            Some(ToolHostPortsResolve::Refuse(held)) => Ok(Resolved::Refused(held.error)),
            bind => {
                let bind = match bind {
                    Some(ToolHostPortsResolve::Bind(held)) => Some(held),
                    _ => None,
                };
                if let Some(at) = bind.as_ref().and_then(|held| held.unmount)
                    && let Some(Some(handle)) = locked(&self.1).get(at as usize)
                {
                    handle.unmount();
                }
                let cancelled = bind.is_some_and(|held| held.cancelled.is_some());
                let cancel = cancelled.then(|| {
                    let caller = CancelToken::new();
                    caller.cancel();
                    caller
                });
                Ok(Resolved::Bound(Bound {
                    context: (),
                    cancel,
                    release: Some(Box::new(move || {
                        locked(&shared).ports.push(ToolHostAnswerPortsItem::Release);
                    })),
                }))
            }
        };
        Box::pin(ready(answer))
    }

    fn admit(
        &self,
        _call: &Admission<'_, String, ()>,
    ) -> BoxFuture<'static, Result<Option<ToolFailure>, Thrown>> {
        let held = logged(&self.0, ToolHostAnswerPortsItem::Admit).and_then(|ports| ports.admit);
        let answer = match held {
            Some(ToolHostPortsAdmit::Throw(held)) => Err(held.message.into()),
            Some(ToolHostPortsAdmit::Refuse(held)) => Ok(Some(held.error)),
            None => Ok(None),
        };
        Box::pin(ready(answer))
    }

    fn around(
        &self,
        _call: Admitted<String, ()>,
        next: Next<()>,
    ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
        let shared = Arc::clone(&self.0);
        let held = logged(&shared, ToolHostAnswerPortsItem::Around).and_then(|ports| ports.around);
        Box::pin(async move {
            match held {
                None => Ok(next.run(None, None).await),
                Some(ToolHostAround::Next(held)) => {
                    let started = (0..held.times)
                        .map(|_| next.run(held.input.clone(), None))
                        .collect();
                    let outcomes = joined(started).await;
                    outcomes
                        .into_iter()
                        .next_back()
                        .ok_or_else(|| "No next ran.".into())
                }
                Some(ToolHostAround::Replace(held)) => {
                    next.run(None, None).await;
                    Ok(held.outcome)
                }
                Some(ToolHostAround::Throw(held)) => {
                    if held.next {
                        let mut left = next.run(None, None);
                        poll_fn(|cx| {
                            let _ = Pin::new(&mut left).poll(cx);
                            Poll::Ready(())
                        })
                        .await;
                    }
                    Err(held.message.into())
                }
                Some(ToolHostAround::Keep(held)) => {
                    locked(&shared).kept = Some(next);
                    Ok(held.outcome)
                }
                Some(ToolHostAround::Wipe(_)) => Ok(wiped(next.run(None, None).await)),
            }
        })
    }

    fn settled(
        &self,
        _call: &Settled<String, ()>,
        outcome: ToolOutcome,
    ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
        let held =
            logged(&self.0, ToolHostAnswerPortsItem::Settled).and_then(|ports| ports.settled);
        let answer = match held {
            Some(ToolHostPortsSettled::Throw(held)) => Err(held.message.into()),
            Some(ToolHostPortsSettled::Answer(held)) => Ok(held.outcome),
            Some(ToolHostPortsSettled::Note(held)) => Ok(ToolOutcome {
                note: Some(held.note),
                ..outcome
            }),
            Some(ToolHostPortsSettled::Wipe(_)) => Ok(wiped(outcome)),
            None => Ok(outcome),
        };
        Box::pin(ready(answer))
    }
}

fn tool_of(shared: &Shared, held: &ToolHostTool) -> Arc<dyn Tool<()>> {
    let seen_by = Arc::clone(shared);
    let seen: Seen<()> = Arc::new(move |given: &Value, call: &Invocation<()>| {
        let mut state = locked(&seen_by);
        state.ports.push(ToolHostAnswerPortsItem::Run);
        state.runs.push(ToolHostRun {
            input: given.clone(),
            room: call.room,
            restores: call.restores,
        });
    });
    let script = Arc::new(Mutex::new(held.answers.iter().map(scripted_of).collect()));
    let inner = scripted_tool(
        Declared {
            listing: held.listing.clone(),
            output_schema: held.output_schema.clone(),
            read_only: held.read_only,
            slots: None,
        },
        script,
        Some(seen),
    );
    let rules = held
        .rules
        .iter()
        .flatten()
        .map(|rule| {
            let key = rule.key.clone();
            Rule {
                message: rule.message.clone(),
                holds: Arc::new(move |given: &Value| match given {
                    Value::Object(record) => record.get(&key).is_none(),
                    _ => true,
                }),
            }
        })
        .collect();
    Arc::new(Ruled { inner, rules })
}

/// Mounts in order, then each call after the one before settled.
pub fn run(input: ToolHostRunInput) -> Outcome<ToolHostRunResult> {
    let shared: Shared = Arc::default();
    let unmounts: Unmounts = Arc::default();
    let host = ToolHost::new(HostOptions {
        ports: Arc::new(Ports(Arc::clone(&shared), Arc::clone(&unmounts))),
        max_input_bytes: input.max_input_bytes.map(|bytes| bytes as usize),
        on_change: None,
    });

    let mut mounts = Vec::new();
    for mount in &input.mounts {
        let made = host.mount(Mount {
            source: mount.source.clone(),
            tools: mount
                .tools
                .iter()
                .map(|held| tool_of(&shared, held))
                .collect(),
            answered: mount.answered.clone(),
            read_only: mount.read_only.is_some(),
        });
        match made {
            Ok(handle) => {
                locked(&unmounts).push(Some(handle));
                mounts.push(Vec::new());
            }
            Err(problems) => {
                locked(&unmounts).push(None);
                mounts.push(
                    problems
                        .into_iter()
                        .map(|problem| ToolHostRunResultMountsItemItem {
                            tool: problem.tool,
                            code: problem.code.as_str().to_owned(),
                            issues: problem.issues,
                        })
                        .collect(),
                );
            }
        }
    }

    let mut calls = Vec::new();
    for (index, call) in input.calls.iter().enumerate() {
        *locked(&shared) = State {
            script: call.ports.clone(),
            ..State::default()
        };
        let called = host.call(
            Envelope {
                caller: "case".to_owned(),
                id: format!("c{}", index + 1),
                tool: call.tool.clone(),
                input: call.input.clone(),
                restores: call.restores.is_some(),
                room: call.room,
                expects: call.shown.as_ref().map(shape_of),
            },
            &CancelToken::new(),
        );
        let outcome = block_on(called)?;
        let kept = locked(&shared).kept.take();
        let late = match kept {
            Some(next) => Some(block_on(next.run(None, None))?),
            None => None,
        };
        let state = std::mem::take(&mut *locked(&shared));
        let shown = rendered(&outcome);
        calls.push(ToolHostAnswer {
            outcome,
            rendered: ToolHostAnswerRendered {
                text: shown.text,
                is_error: shown.is_error,
                structured: shown.structured,
            },
            ports: state.ports,
            runs: state.runs,
            late,
        });
    }
    Ok(ToolHostRunResult {
        mounts,
        descriptors: host.descriptors(),
        listings: host.listings(),
        calls,
    })
}

/// A call that plants its entries first.
pub struct PackCall {
    pub tool: String,
    pub input: Value,
    /// Names the call's owner. Default `case`.
    pub caller: Option<String>,
    pub room: Option<u64>,
    pub plant: Option<Vec<TreeEntry>>,
    /// Cancels the call's token after this many milliseconds.
    pub cancel_after_ms: Option<u64>,
}

/// Told each outcome as it settles.
pub type Settle = Box<dyn Fn(&ToolOutcome) + Send + Sync>;

/// A mounted pack's run.
pub struct PackRun<'a> {
    pub folder: &'a Path,
    pub tree: &'a [TreeEntry],
    pub source: &'a str,
    pub settle: Settle,
    pub max_input_bytes: Option<usize>,
    pub calls: Vec<PackCall>,
}

pub struct PackAnswers {
    pub answers: Vec<ToolOutcome>,
    pub tree: Vec<TreeEntry>,
}

/// Binds every call; settles through the run's callback.
struct PackPorts(Option<Settle>);

impl HostPorts<String, String> for PackPorts {
    fn resolve(
        &self,
        envelope: &Envelope<String>,
    ) -> BoxFuture<'static, Result<Resolved<String>, Thrown>> {
        Box::pin(ready(Ok(Resolved::Bound(Bound {
            context: envelope.caller.clone(),
            cancel: None,
            release: None,
        }))))
    }

    fn settled(
        &self,
        _call: &Settled<String, String>,
        outcome: ToolOutcome,
    ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
        if let Some(settle) = &self.0 {
            settle(&outcome);
        }
        Box::pin(ready(Ok(outcome)))
    }
}

fn pack_host(
    ports: PackPorts,
    max_input_bytes: Option<usize>,
    source: &str,
    tools: Vec<Arc<dyn Tool<String>>>,
) -> Outcome<ToolHost<String, String>> {
    let host = ToolHost::new(HostOptions {
        ports: Arc::new(ports),
        max_input_bytes,
        on_change: None,
    });
    host.mount(Mount {
        source: source.to_owned(),
        tools,
        answered: Vec::new(),
        read_only: false,
    })
    .map_err(|_| "the pack did not mount".to_owned())?;
    Ok(host)
}

/// One pack run: its answers and the planted tree. Calls run one at a time.
pub fn mounted_pack(
    run: PackRun<'_>,
    tools: impl FnOnce() -> Outcome<Vec<Arc<dyn Tool<String>>>>,
) -> Outcome<PackAnswers> {
    plant(run.folder, run.tree).map_err(failed)?;
    let ports = PackPorts(Some(run.settle));
    let host = pack_host(ports, run.max_input_bytes, run.source, tools()?)?;
    let mut answers = Vec::new();
    for (index, call) in run.calls.into_iter().enumerate() {
        if let Some(entries) = &call.plant {
            plant(run.folder, entries).map_err(failed)?;
        }
        let envelope = Envelope {
            caller: call.caller.unwrap_or_else(|| "case".to_owned()),
            id: format!("call-{index}"),
            tool: call.tool,
            input: call.input,
            restores: false,
            room: call.room,
            expects: None,
        };
        let cancel = CancelToken::new();
        if let Some(ms) = call.cancel_after_ms {
            let token = cancel.clone();
            let _ = nyaaai_process::threads::start(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                token.cancel();
            });
        }
        answers.push(block_on(host.call(envelope, &cancel))?);
    }
    Ok(PackAnswers {
        answers,
        tree: dumped(run.folder, "").map_err(failed)?,
    })
}

/// A pack's descriptors, as a host lists them.
pub fn pack_descriptors(
    source: &str,
    tools: Vec<Arc<dyn Tool<String>>>,
) -> Outcome<Vec<ToolDescriptor>> {
    Ok(pack_host(PackPorts(None), None, source, tools)?.descriptors())
}
