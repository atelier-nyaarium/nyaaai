//! The tool host: what is mounted, and the one path every call takes.
//!
//! The engine spawns nothing. A `next` runs once its future is first polled, and one the wrapper
//! left unfinished is polled to its end inside the call's own future. A call future dropped at a
//! stop still runs its release.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::future::{Future, poll_fn};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Wake, Waker};

use nyaaai_contract::cancel::{CancelListener, CancelToken};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Record, Value};
use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolCall, ToolListing};
use nyaaai_contract::shapes::thread::{
    CallEffect, CallEffectWritten, CallEffectWrittenViewsItem, CallStatus,
};
use nyaaai_contract::shapes::tool::{ToolDescriptor, ToolFailure, ToolOutcome};
use nyaaai_contract::strict_schema::{normalize_schema, schema_problems, validate};
use nyaaai_contract::text::utf8_length;

use super::render::{answer_of, failed, issue_lines};
use super::tool::{
    Admission, Admitted, Declared, Envelope, HostOptions, HostPorts, Invocation, Mount, MountCode,
    MountProblem, Ran, Release, Resolved, Settled, Thrown, Tool,
};
use crate::conversation::tools::{answers_itself, shape_of};
use crate::kinds::join::told;
use crate::prompts::{
    CANCELLED_FIX, CRASHED_FIX, HOST_FAILED_FIX, INPUT_TOO_LARGE_FIX, INVALID_OUTPUT_FIX,
    NEXT_AFTER_END, TOOL_STALE_NO_RELOAD_FIX, UNKNOWN_TOOL_FIX, cancelled, crashed, host_failed,
    input_too_large, invalid_input_fix, invalid_output, tool_changed, tool_removed, tool_stale_fix,
    unknown_tool,
};

////////////////////////////////
//  Interfaces & Types

struct Held<C> {
    tool: Arc<dyn Tool<C>>,
    descriptor: ToolDescriptor,
    /// Normalized.
    input: Value,
    output: Value,
    /// As a conversation fingerprints its listing.
    shape: String,
}

struct Mounting<C> {
    id: u64,
    tools: Vec<Arc<Held<C>>>,
    answered: Vec<ToolListing>,
}

struct Mounts<C> {
    mounts: Vec<Mounting<C>>,
    tools: HashMap<String, Arc<Held<C>>>,
    names: HashSet<String>,
    made: u64,
}

struct Shared<K, C> {
    ports: Arc<dyn HostPorts<K, C>>,
    max_input_bytes: usize,
    on_change: Option<Arc<dyn Fn() + Send + Sync>>,
    mounts: Mutex<Mounts<C>>,
    /// Bumped under the mounts lock at each change.
    revision: AtomicU64,
    telling: Mutex<Telling>,
}

/// The revision last told, and whether someone is telling.
#[derive(Default)]
struct Telling {
    told: u64,
    busy: bool,
}

/// Undoes one mount; a second call does nothing.
pub struct Unmount(Box<dyn Fn() + Send + Sync>);

impl Unmount {
    pub fn unmount(&self) {
        (self.0)();
    }
}

/// What one admitted call's `next` runs with.
struct Admit<C> {
    held: Arc<Held<C>>,
    max_input_bytes: usize,
    /// Checked.
    input: Value,
    context: C,
    id: String,
    room: Option<u64>,
    restores: bool,
    cancel: CancelToken,
    /// Keeps the caller's cancel joined to `cancel`.
    _joined: Option<CancelListener>,
    /// Writes that landed, in the order they came.
    landed: Mutex<Vec<CallEffect>>,
}

/// Runs the handler; each absent argument is the admitted call's. A rewritten input is checked again.
pub struct Next<C> {
    admit: Arc<Admit<C>>,
    started: Arc<Mutex<Vec<Arc<Started>>>>,
    closing: Arc<Closing>,
}

/// One `next`; its handler runs once first polled.
pub struct NextCall {
    started: Arc<Started>,
}

/// A `next` whoever waits may poll: the wrapper, then the host.
struct Started {
    slot: Mutex<Slot>,
    wakers: Arc<Wakers>,
    closing: Arc<Closing>,
}

/// A wrapper's `next` starts handlers until the wrapper ends.
struct Closing {
    open: AtomicBool,
    name: String,
}

struct Slot {
    running: Option<BoxFuture<'static, ToolOutcome>>,
    polled: bool,
    /// Held until its poller takes it.
    outcome: Option<ToolOutcome>,
}

/// Wakes every poller of one `next`.
#[derive(Default)]
struct Wakers(Mutex<Vec<Waker>>);

/// The caller's release: run when the call settled, or when its future was dropped.
struct Releasing(Option<Release>);

/// Closes `next` when its wrapper ended, or when the call was dropped.
struct Closes(Arc<Closing>);

/// `K` names a caller to its door; `C` is what the consumer hands each handler.
pub struct ToolHost<K, C> {
    shared: Arc<Shared<K, C>>,
}

////////////////////////////////
//  Constants

pub const DEFAULT_MAX_INPUT_BYTES: usize = 1024 * 1024;

const MAX_NAME_LENGTH: usize = 64;

/// A number, a boolean or a null in the size count.
const SCALAR_BYTES: usize = 8;

////////////////////////////////
//  Functions & Helpers

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Drops what consumer code made; a panic in the drop stops here, its payload leaked.
fn dropped<T>(value: T) {
    if let Err(payload) = catch_unwind(AssertUnwindSafe(move || drop(value))) {
        std::mem::forget(payload);
    }
}

/// What a panic carried, as text. The payload is dropped behind the boundary.
fn panic_text(payload: Box<dyn Any + Send>) -> String {
    let text = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_else(|| "panicked".to_owned());
    dropped(payload);
    text
}

/// Makes and runs a consumer's future; a panic in either ends it with the panic's text.
async fn caught<F: Future>(make: impl FnOnce() -> F) -> Result<F::Output, String> {
    let mut slot = match catch_unwind(AssertUnwindSafe(make)) {
        Ok(future) => Some(Box::pin(future)),
        Err(payload) => return Err(panic_text(payload)),
    };
    poll_fn(|cx| {
        // Ended: the await never polls past its outcome.
        let Some(future) = slot.as_mut() else {
            return Poll::Pending;
        };
        let outcome = match catch_unwind(AssertUnwindSafe(|| future.as_mut().poll(cx))) {
            Ok(Poll::Pending) => return Poll::Pending,
            Ok(Poll::Ready(held)) => Ok(held),
            Err(payload) => Err(panic_text(payload)),
        };
        // Out of its slot before it drops: nothing polls it again.
        dropped(slot.take());
        Poll::Ready(outcome)
    })
    .await
}

/// What every provider takes as a tool's name.
fn name_fits(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LENGTH
        && name
            .bytes()
            .all(|unit| unit.is_ascii_alphanumeric() || unit == b'_' || unit == b'-')
}

/// UTF-8 bytes of every string and key; counting stops once past `limit`.
fn size_of(value: &Value, limit: usize) -> usize {
    let mut total = 0;
    let mut pending = vec![value];
    while total <= limit
        && let Some(next) = pending.pop()
    {
        match next {
            Value::String(text) => total += utf8_length(text),
            Value::Array(items) => pending.extend(items),
            Value::Object(object) => {
                for (key, each) in object.iter() {
                    total += utf8_length(key);
                    pending.push(each);
                }
            }
            _ => total += SCALAR_BYTES,
        }
    }
    total
}

/// A descriptor less what only its host reads.
pub fn listing_of(descriptor: &ToolDescriptor) -> ToolListing {
    ToolListing {
        name: descriptor.name.clone(),
        description: descriptor.description.clone(),
        input_schema: descriptor.input_schema.clone(),
        concurrent: descriptor.concurrent,
        parks: descriptor.parks,
        restores: descriptor.restores,
        pinned: descriptor.pinned,
        searches: descriptor.searches,
        reloads: descriptor.reloads,
    }
}

fn descriptor_of(declared: &Declared, source: &str) -> ToolDescriptor {
    let listing = &declared.listing;
    ToolDescriptor {
        name: listing.name.clone(),
        description: listing.description.clone(),
        input_schema: listing.input_schema.clone(),
        concurrent: listing.concurrent,
        parks: listing.parks,
        restores: listing.restores,
        pinned: listing.pinned,
        searches: listing.searches,
        reloads: listing.reloads,
        source: source.to_owned(),
        output_schema: declared.output_schema.clone(),
        read_only: declared.read_only,
        slots: declared.slots.clone(),
    }
}

fn failure(code: &str, message: String, fix: String) -> ToolFailure {
    ToolFailure {
        code: code.to_owned(),
        message,
        fix,
    }
}

fn refused(code: &str, message: String, fix: String) -> ToolOutcome {
    failed(CallStatus::Refused, failure(code, message, fix))
}

fn host_failure(name: &str, thrown: &Thrown) -> ToolOutcome {
    hosted(name, &thrown.to_string())
}

fn hosted(name: &str, message: &str) -> ToolOutcome {
    failed(
        CallStatus::Failed,
        failure(
            "hostFailed",
            host_failed(name, message),
            HOST_FAILED_FIX.to_owned(),
        ),
    )
}

/// Traits are outside the shape: a restore runs only on a tool that restores now.
fn restoring(descriptor: &ToolDescriptor) -> bool {
    descriptor.read_only.is_some() && (descriptor.restores.is_some() || descriptor.pinned.is_some())
}

fn stopped(name: &str) -> ToolOutcome {
    failed(
        CallStatus::Cancelled,
        failure("cancelled", cancelled(name), CANCELLED_FIX.to_owned()),
    )
}

/// The writes that landed, as one effect: those sharing the first one's scope.
fn writes_of(landed: &[CallEffect]) -> Option<CallEffect> {
    let Some(CallEffect::Written(first)) = landed.first() else {
        return None;
    };
    let mut files: Vec<String> = Vec::new();
    let mut views: Vec<CallEffectWrittenViewsItem> = Vec::new();
    for effect in landed {
        let CallEffect::Written(written) = effect else {
            continue;
        };
        if written.scope != first.scope {
            continue;
        }
        for file in &written.files {
            if !files.contains(file) {
                files.push(file.clone());
            }
        }
        // A file's view is the last landed, where its first stood.
        for view in written.views.iter().flatten() {
            match views.iter_mut().find(|held| held.file == view.file) {
                Some(held) => *held = view.clone(),
                None => views.push(view.clone()),
            }
        }
    }
    Some(CallEffect::Written(CallEffectWritten {
        files,
        views: (!views.is_empty()).then_some(views),
        scope: first.scope.clone(),
    }))
}

/// A landed write outlives what came after it; writes of its scope join it.
fn kept(outcome: ToolOutcome, effect: Option<CallEffect>) -> ToolOutcome {
    let Some(effect @ CallEffect::Written(_)) = effect else {
        return outcome;
    };
    // The receipt leads for scope and ends for views: the last landed view wins.
    let landed = match &outcome.effect {
        None => vec![effect],
        Some(after) => vec![effect.clone(), after.clone(), effect],
    };
    match writes_of(&landed) {
        Some(joined) => ToolOutcome {
            effect: Some(joined),
            ..outcome
        },
        None => outcome,
    }
}

/// The door's cancel, joined with the caller's. A handler's token is always its own child.
fn joined(
    door: &CancelToken,
    caller: Option<&CancelToken>,
) -> (CancelToken, Option<CancelListener>) {
    let cancel = door.child();
    let Some(caller) = caller else {
        return (cancel, None);
    };
    let told = cancel.clone();
    let listener: CancelListener = Arc::new(move || told.cancel());
    caller.on_cancel(&listener);
    if caller.is_cancelled() {
        cancel.cancel();
    }
    (cancel, Some(listener))
}

/// The size limit, the schema, then the tool's own rules.
fn checked<C>(
    held: &Held<C>,
    input: &Value,
    max_input_bytes: usize,
) -> Result<Value, Box<ToolOutcome>> {
    let name = held.descriptor.name.as_str();
    if size_of(input, max_input_bytes) > max_input_bytes {
        return Err(Box::new(refused(
            "inputTooLarge",
            input_too_large(name, &number_text(max_input_bytes as f64)),
            INPUT_TOO_LARGE_FIX.to_owned(),
        )));
    }
    let invalid = |lines: Vec<String>| {
        Box::new(refused(
            "invalidInput",
            lines.join("\n"),
            invalid_input_fix(name),
        ))
    };
    let issues = validate(&held.input, input);
    if !issues.is_empty() {
        return Err(invalid(issue_lines(&issues)));
    }
    let rules = catch_unwind(AssertUnwindSafe(|| {
        held.tool
            .rules()
            .iter()
            .filter(|rule| !(rule.holds)(input))
            .map(|rule| rule.message.clone())
            .collect::<Vec<_>>()
    }));
    let broken = match rules {
        Ok(broken) => broken,
        Err(payload) => return Err(Box::new(hosted(name, &panic_text(payload)))),
    };
    if !broken.is_empty() {
        return Err(invalid(broken));
    }
    Ok(input.clone())
}

async fn ran<C>(admit: &Admit<C>, input: Value, context: C) -> ToolOutcome {
    let name = admit.held.descriptor.name.as_str();
    let cancel = &admit.cancel;
    if cancel.is_cancelled() {
        return stopped(name);
    }
    let running = caught(|| {
        admit.held.tool.run(
            input,
            Invocation {
                id: admit.id.clone(),
                // Its own child: a handler that cancels stops nothing beside it.
                cancel: cancel.child(),
                context,
                room: admit.room,
                restores: admit.restores,
            },
        )
    });
    let message = match running.await {
        Ok(Ok(ran)) => Ok(ran),
        Ok(Err(_)) | Err(_) if cancel.is_cancelled() => return stopped(name),
        Ok(Err(thrown)) => Err(thrown.to_string()),
        Err(panic) => Err(panic),
    };
    let ran = match message {
        Ok(ran) => ran,
        Err(message) => {
            return failed(
                CallStatus::Failed,
                failure("crashed", crashed(name, &message), CRASHED_FIX.to_owned()),
            );
        }
    };
    let (value, effect, note, slots) = match ran {
        Ran::Failure {
            error,
            effect,
            slots,
        } => {
            return ToolOutcome {
                status: CallStatus::Refused,
                value: None,
                error: Some(error),
                effect,
                note: None,
                issues: None,
                slots,
            };
        }
        Ran::Value {
            value,
            effect,
            note,
            slots,
        } => (value, effect, note, slots),
    };
    let issues = validate(&admit.held.output, &value);
    // A landed write cannot be refused.
    if issues.is_empty() || matches!(effect, Some(CallEffect::Written(_))) {
        return ToolOutcome {
            status: CallStatus::Ok,
            value: Some(value),
            error: None,
            effect,
            note,
            issues: (!issues.is_empty()).then(|| issue_lines(&issues)),
            slots,
        };
    }
    // The model reads none of it, so what it claims to have shown is dropped.
    failed(
        CallStatus::Failed,
        failure(
            "invalidOutput",
            invalid_output(name),
            INVALID_OUTPUT_FIX.to_owned(),
        ),
    )
}

/// Ends once every `next` that was polled has ended; one never polled never ran.
async fn finished(started: &[Arc<Started>]) {
    poll_fn(|cx| {
        let mut ended = true;
        for each in started {
            let mut slot = locked(&each.slot);
            if slot.polled && !each.step(&mut slot, cx) {
                ended = false;
            }
        }
        if ended {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
}

impl Wakers {
    fn add(&self, waker: &Waker) {
        let mut held = locked(&self.0);
        if !held.iter().any(|each| each.will_wake(waker)) {
            held.push(waker.clone());
        }
    }
}

impl Wake for Wakers {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        let held = std::mem::take(&mut *locked(&self.0));
        for waker in held {
            waker.wake();
        }
    }
}

impl Started {
    /// Polls the handler for whoever waits; true once it ended.
    fn step(&self, slot: &mut Slot, cx: &Context<'_>) -> bool {
        let Some(running) = slot.running.as_mut() else {
            return true;
        };
        self.wakers.add(cx.waker());
        let waker = Waker::from(Arc::clone(&self.wakers));
        match running.as_mut().poll(&mut Context::from_waker(&waker)) {
            Poll::Pending => false,
            Poll::Ready(outcome) => {
                slot.running = None;
                slot.outcome = Some(outcome);
                true
            }
        }
    }
}

impl Future for NextCall {
    type Output = ToolOutcome;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<ToolOutcome> {
        let started = &self.started;
        let mut slot = locked(&started.slot);
        // Under the slot's lock, so the closing wait sees it polled or never.
        if !slot.polled && !started.closing.open.load(AtomicOrdering::SeqCst) {
            slot.running = None;
            slot.outcome = Some(hosted(&started.closing.name, NEXT_AFTER_END));
        }
        slot.polled = true;
        if !started.step(&mut slot, cx) {
            return Poll::Pending;
        }
        slot.outcome.take().map_or(Poll::Pending, Poll::Ready)
    }
}

impl<C> Clone for Next<C> {
    fn clone(&self) -> Self {
        Self {
            admit: Arc::clone(&self.admit),
            started: Arc::clone(&self.started),
            closing: Arc::clone(&self.closing),
        }
    }
}

impl<C: Clone + Send + Sync + 'static> Next<C> {
    pub fn run(&self, input: Option<Value>, context: Option<C>) -> NextCall {
        let admit = Arc::clone(&self.admit);
        let running: BoxFuture<'static, ToolOutcome> = Box::pin(async move {
            let checked = match input {
                None => Ok(admit.input.clone()),
                Some(input) => checked(&admit.held, &input, admit.max_input_bytes),
            };
            let outcome = match checked {
                Ok(input) => {
                    let context = context.unwrap_or_else(|| admit.context.clone());
                    ran(&admit, input, context).await
                }
                Err(outcome) => *outcome,
            };
            if let Some(effect @ CallEffect::Written(_)) = &outcome.effect {
                locked(&admit.landed).push(effect.clone());
            }
            outcome
        });
        let started = Arc::new(Started {
            slot: Mutex::new(Slot {
                running: Some(running),
                polled: false,
                outcome: None,
            }),
            wakers: Arc::default(),
            closing: Arc::clone(&self.closing),
        });
        locked(&self.started).push(Arc::clone(&started));
        NextCall { started }
    }
}

impl Releasing {
    fn run(&mut self) {
        if let Some(release) = self.0.take() {
            // The call's outcome stands.
            if let Err(payload) = catch_unwind(AssertUnwindSafe(release)) {
                dropped(payload);
            }
        }
    }
}

impl Drop for Releasing {
    fn drop(&mut self) {
        self.run();
    }
}

impl Drop for Closes {
    fn drop(&mut self) {
        self.0.open.store(false, AtomicOrdering::SeqCst);
    }
}

fn refuse(
    problems: &mut Vec<MountProblem>,
    tool: &str,
    code: MountCode,
    issues: Option<Vec<String>>,
) {
    problems.push(MountProblem {
        tool: tool.to_owned(),
        code,
        issues,
    });
}

fn named(name: &str, taken: &mut HashSet<String>, problems: &mut Vec<MountProblem>) {
    if !name_fits(name) {
        refuse(problems, name, MountCode::BadName, None);
    }
    if !taken.insert(name.to_owned()) {
        refuse(problems, name, MountCode::Duplicate, None);
    }
}

/// Its normalized form, after any problems are noted.
fn schema_of(
    schema: &Record<Value>,
    name: &str,
    code: MountCode,
    problems: &mut Vec<MountProblem>,
) -> Value {
    let normalized = normalize_schema(&Value::Object(schema.clone()));
    let issues = schema_problems(&normalized);
    if !issues.is_empty() {
        refuse(problems, name, code, Some(issue_lines(&issues)));
    }
    normalized
}

impl<K, C> Shared<K, C>
where
    K: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    /// One teller at a time tells of the newest change. A change made meanwhile, by the listener
    /// too, is told after; what the listener panics with changes nothing.
    fn changed(&self) {
        let Some(listener) = &self.on_change else {
            return;
        };
        {
            let mut telling = locked(&self.telling);
            if telling.busy {
                return;
            }
            telling.busy = true;
        }
        loop {
            {
                let mut telling = locked(&self.telling);
                let now = self.revision.load(AtomicOrdering::SeqCst);
                if now == telling.told {
                    telling.busy = false;
                    return;
                }
                telling.told = now;
            }
            told(|| listener());
        }
    }

    fn unmount(&self, id: u64) {
        {
            let mut held = locked(&self.mounts);
            let Some(at) = held.mounts.iter().position(|each| each.id == id) else {
                return;
            };
            let mounting = held.mounts.remove(at);
            for each in &mounting.tools {
                held.tools.remove(&each.descriptor.name);
                held.names.remove(&each.descriptor.name);
            }
            for listing in &mounting.answered {
                held.names.remove(&listing.name);
            }
            self.revision.fetch_add(1, AtomicOrdering::SeqCst);
        }
        self.changed();
    }

    /// The tool was replaced or unmounted between a caller's check and its call.
    fn stale_tool(&self, code: &str, message: String) -> ToolOutcome {
        let reload = locked(&self.mounts)
            .mounts
            .iter()
            .flat_map(|mount| &mount.answered)
            .find(|listing| listing.reloads.is_some())
            .map(|listing| listing.name.clone());
        refused(
            code,
            message,
            reload.map_or_else(
                || TOOL_STALE_NO_RELOAD_FIX.to_owned(),
                |reload| tool_stale_fix(&reload),
            ),
        )
    }

    async fn call(self: Arc<Self>, envelope: Envelope<K>, door: CancelToken) -> ToolOutcome {
        let mut releasing = Releasing(None);
        let mut settled = Settled {
            envelope: envelope.clone(),
            descriptor: None,
            context: None,
        };
        let name = envelope.tool.as_str();
        let outcome = match caught(|| self.ports.resolve(&envelope)).await {
            Err(panic) => hosted(name, &panic),
            Ok(Err(thrown)) => host_failure(name, &thrown),
            Ok(Ok(Resolved::Refused(error))) => failed(CallStatus::Refused, error),
            Ok(Ok(Resolved::Bound(bound))) => {
                releasing.0 = bound.release;
                settled.context = Some(bound.context.clone());
                let held = locked(&self.mounts).tools.get(name).cloned();
                settled.descriptor = held.as_ref().map(|held| held.descriptor.clone());
                match held {
                    // A caller that was shown the tool is told it left, not that it never was.
                    None if envelope.expects.is_some() => {
                        self.stale_tool("toolRemoved", tool_removed(name))
                    }
                    None => refused(
                        "unknownTool",
                        unknown_tool(name),
                        UNKNOWN_TOOL_FIX.to_owned(),
                    ),
                    Some(held)
                        if envelope
                            .expects
                            .as_ref()
                            .is_some_and(|expects| *expects != held.shape) =>
                    {
                        self.stale_tool("toolChanged", tool_changed(name))
                    }
                    Some(held) if envelope.restores && !restoring(&held.descriptor) => {
                        self.stale_tool("toolChanged", tool_changed(name))
                    }
                    Some(held) => {
                        self.admitted(&envelope, held, bound.context, bound.cancel, &door)
                            .await
                    }
                }
            }
        };
        let receipt = outcome.effect.clone();
        let outcome = match caught(|| self.ports.settled(&settled, outcome)).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(thrown)) => host_failure(name, &thrown),
            Err(panic) => hosted(name, &panic),
        };
        let outcome = kept(outcome, receipt);
        releasing.run();
        outcome
    }

    async fn admitted(
        &self,
        envelope: &Envelope<K>,
        held: Arc<Held<C>>,
        context: C,
        caller: Option<CancelToken>,
        door: &CancelToken,
    ) -> ToolOutcome {
        let name = held.descriptor.name.clone();
        let admitting = caught(|| {
            self.ports.admit(&Admission {
                envelope,
                descriptor: &held.descriptor,
                context: &context,
            })
        });
        match admitting.await {
            Err(panic) => return hosted(&name, &panic),
            Ok(Err(thrown)) => return host_failure(&name, &thrown),
            Ok(Ok(Some(denied))) => return failed(CallStatus::Refused, denied),
            Ok(Ok(None)) => {}
        }
        let input = match checked(&held, &envelope.input, self.max_input_bytes) {
            Ok(input) => input,
            Err(outcome) => return *outcome,
        };

        let (cancel, listener) = joined(door, caller.as_ref());
        let admit = Arc::new(Admit {
            held: Arc::clone(&held),
            max_input_bytes: self.max_input_bytes,
            input: input.clone(),
            context: context.clone(),
            id: envelope.id.clone(),
            room: envelope.room,
            restores: envelope.restores,
            cancel: cancel.clone(),
            _joined: listener,
            landed: Mutex::default(),
        });
        let started = Arc::new(Mutex::new(Vec::new()));
        let closing = Arc::new(Closing {
            open: AtomicBool::new(true),
            name: name.clone(),
        });
        let closes = Closes(Arc::clone(&closing));
        let next = Next {
            admit: Arc::clone(&admit),
            started: Arc::clone(&started),
            closing,
        };
        let around = caught(|| {
            self.ports.around(
                Admitted {
                    envelope: envelope.clone(),
                    descriptor: held.descriptor.clone(),
                    context,
                    input,
                    cancel,
                },
                next,
            )
        });
        let outcome = match around.await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(thrown)) => host_failure(&name, &thrown),
            Err(panic) => hosted(&name, &panic),
        };
        // A `next` kept past its wrapper runs nothing.
        drop(closes);
        // A wrapper may answer or throw while a handler it started still runs.
        let started: Vec<Arc<Started>> = locked(&started).clone();
        finished(&started).await;
        let landed = writes_of(&locked(&admit.landed));
        kept(outcome, landed)
    }
}

impl<K, C> Clone for ToolHost<K, C> {
    fn clone(&self) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
        }
    }
}

impl<K, C> ToolHost<K, C>
where
    K: Clone + Send + Sync + 'static,
    C: Clone + Send + Sync + 'static,
{
    pub fn new(options: HostOptions<K, C>) -> Self {
        Self {
            shared: Arc::new(Shared {
                ports: options.ports,
                max_input_bytes: options.max_input_bytes.unwrap_or(DEFAULT_MAX_INPUT_BYTES),
                on_change: options.on_change,
                mounts: Mutex::new(Mounts {
                    mounts: Vec::new(),
                    tools: HashMap::new(),
                    names: HashSet::new(),
                    made: 0,
                }),
                revision: AtomicU64::new(0),
                telling: Mutex::default(),
            }),
        }
    }

    /// All of a mount, or none of it.
    pub fn mount(&self, mount: Mount<C>) -> Result<Unmount, Vec<MountProblem>> {
        // Read before the lock, since a descriptor may call the host: each name, then its other problems.
        let mut read: Vec<(String, Vec<MountProblem>)> = Vec::new();
        let mut tools = Vec::new();
        for tool in &mount.tools {
            let declared = tool.descriptor();
            let listing = &declared.listing;
            let name = listing.name.as_str();
            let mut problems = Vec::new();
            if answers_itself(listing) {
                refuse(&mut problems, name, MountCode::EngineAnswers, None);
            }
            if mount.read_only && declared.read_only.is_none() {
                refuse(&mut problems, name, MountCode::NotReadOnly, None);
            }
            let again = listing.restores.is_some() || listing.pinned.is_some();
            if again && declared.read_only.is_none() {
                refuse(&mut problems, name, MountCode::RestoresWrite, None);
            }
            let input = schema_of(
                &listing.input_schema,
                name,
                MountCode::BadInputSchema,
                &mut problems,
            );
            let output = schema_of(
                &declared.output_schema,
                name,
                MountCode::BadOutputSchema,
                &mut problems,
            );
            tools.push(Arc::new(Held {
                tool: Arc::clone(tool),
                descriptor: descriptor_of(declared, &mount.source),
                input,
                output,
                shape: shape_of(listing),
            }));
            read.push((name.to_owned(), problems));
        }
        for listing in &mount.answered {
            let name = listing.name.as_str();
            let mut problems = Vec::new();
            let traits = [listing.parks, listing.searches, listing.reloads]
                .iter()
                .filter(|trait_| trait_.is_some())
                .count();
            if traits == 0 {
                refuse(&mut problems, name, MountCode::NoHandler, None);
            }
            if traits > 1 {
                refuse(&mut problems, name, MountCode::ManyTraits, None);
            }
            schema_of(
                &listing.input_schema,
                name,
                MountCode::BadInputSchema,
                &mut problems,
            );
            read.push((name.to_owned(), problems));
        }
        let id = {
            let mut held = locked(&self.shared.mounts);
            let mut problems = Vec::new();
            let mut taken = held.names.clone();
            for (name, own) in read {
                named(&name, &mut taken, &mut problems);
                problems.extend(own);
            }
            if !problems.is_empty() {
                return Err(problems);
            }
            held.made += 1;
            let id = held.made;
            for each in &tools {
                held.tools
                    .insert(each.descriptor.name.clone(), Arc::clone(each));
            }
            held.names = taken;
            held.mounts.push(Mounting {
                id,
                tools,
                answered: mount.answered,
            });
            self.shared.revision.fetch_add(1, AtomicOrdering::SeqCst);
            id
        };
        self.shared.changed();
        let shared = Arc::downgrade(&self.shared);
        Ok(Unmount(Box::new(move || {
            if let Some(shared) = shared.upgrade() {
                shared.unmount(id);
            }
        })))
    }

    /// Every mounted tool with a handler, in mount order.
    pub fn descriptors(&self) -> Vec<ToolDescriptor> {
        locked(&self.shared.mounts)
            .mounts
            .iter()
            .flat_map(|mount| mount.tools.iter().map(|held| held.descriptor.clone()))
            .collect()
    }

    /// What a conversation's options take, in mount order.
    pub fn listings(&self) -> Vec<ToolListing> {
        locked(&self.shared.mounts)
            .mounts
            .iter()
            .flat_map(|mount| {
                let tools = mount.tools.iter().map(|held| listing_of(&held.descriptor));
                tools.chain(mount.answered.iter().cloned())
            })
            .collect()
    }

    /// The engine's door.
    pub fn answer(
        &self,
        caller: K,
        call: &ToolCall,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, ToolAnswer> {
        let called = self.call(
            Envelope {
                caller,
                id: call.id.clone(),
                tool: call.tool.clone(),
                input: call.input.clone(),
                restores: call.restores.is_some(),
                room: call.room,
                expects: call.shape.clone(),
            },
            cancel,
        );
        Box::pin(async move { answer_of(called.await) })
    }

    /// Every door's path. Never fails.
    pub fn call(
        &self,
        envelope: Envelope<K>,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, ToolOutcome> {
        let shared = Arc::clone(&self.shared);
        let door = cancel.clone();
        Box::pin(shared.call(envelope, door))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;
    use crate::tools::tool::{Bound, Rule};

    struct Ports {
        released: Arc<AtomicBool>,
        /// Answers while a started `next` still runs.
        leaves_one: bool,
    }

    struct Pending {
        declared: Declared,
        runs: Arc<AtomicUsize>,
    }

    fn listing(name: &str) -> ToolListing {
        let mut schema = Record::new();
        schema.insert("type", Value::from("object"));
        ToolListing {
            name: name.to_owned(),
            description: String::new(),
            input_schema: schema,
            concurrent: None,
            parks: None,
            restores: None,
            pinned: None,
            searches: None,
            reloads: None,
        }
    }

    /// Writes `a`, after one pending poll.
    fn written() -> BoxFuture<'static, Result<Ran, Thrown>> {
        let mut once = false;
        Box::pin(poll_fn(move |cx| {
            if !once {
                once = true;
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            Poll::Ready(Ok(Ran::Value {
                value: Value::Null,
                effect: Some(CallEffect::Written(CallEffectWritten {
                    files: vec!["a".to_owned()],
                    views: None,
                    scope: None,
                })),
                note: None,
                slots: None,
            }))
        }))
    }

    impl Tool<()> for Pending {
        fn descriptor(&self) -> &Declared {
            &self.declared
        }

        fn run(
            &self,
            _input: Value,
            _call: Invocation<()>,
        ) -> BoxFuture<'static, Result<Ran, Thrown>> {
            self.runs.fetch_add(1, Ordering::SeqCst);
            written()
        }
    }

    impl HostPorts<(), ()> for Ports {
        fn resolve(
            &self,
            _envelope: &Envelope<()>,
        ) -> BoxFuture<'static, Result<Resolved<()>, Thrown>> {
            let released = Arc::clone(&self.released);
            Box::pin(std::future::ready(Ok(Resolved::Bound(Bound {
                context: (),
                cancel: None,
                release: Some(Box::new(move || released.store(true, Ordering::SeqCst))),
            }))))
        }

        fn around(
            &self,
            _call: Admitted<(), ()>,
            next: Next<()>,
        ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
            let leaves_one = self.leaves_one;
            Box::pin(async move {
                let unpolled = next.run(None, None);
                drop(unpolled);
                let mut left = next.run(None, None);
                if !leaves_one {
                    return Ok(left.await);
                }
                poll_fn(|cx| {
                    let _ = Pin::new(&mut left).poll(cx);
                    Poll::Ready(())
                })
                .await;
                Ok(failed(
                    CallStatus::Failed,
                    failure("wrapper", String::new(), String::new()),
                ))
            })
        }
    }

    fn host(leaves_one: bool) -> (ToolHost<(), ()>, Arc<AtomicBool>, Arc<AtomicUsize>) {
        let released = Arc::new(AtomicBool::new(false));
        let runs = Arc::new(AtomicUsize::new(0));
        let host = ToolHost::new(HostOptions {
            ports: Arc::new(Ports {
                released: Arc::clone(&released),
                leaves_one,
            }),
            max_input_bytes: None,
            on_change: None,
        });
        let tool = Pending {
            declared: Declared {
                listing: listing("write"),
                output_schema: Record::new(),
                read_only: None,
                slots: None,
            },
            runs: Arc::clone(&runs),
        };
        let mounted = host.mount(Mount {
            source: "test".to_owned(),
            tools: vec![Arc::new(tool)],
            answered: Vec::new(),
            read_only: false,
        });
        assert!(mounted.is_ok());
        (host, released, runs)
    }

    fn envelope() -> Envelope<()> {
        Envelope {
            caller: (),
            id: "c".to_owned(),
            tool: "write".to_owned(),
            input: Value::Object(Record::new()),
            restores: false,
            room: None,
            expects: None,
        }
    }

    fn poll_now(future: &mut BoxFuture<'static, ToolOutcome>) -> Poll<ToolOutcome> {
        future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn finishes_a_next_the_wrapper_left_and_keeps_its_write() {
        let (host, released, runs) = host(true);
        let mut call = host.call(envelope(), &CancelToken::new());
        let outcome = loop {
            if let Poll::Ready(outcome) = poll_now(&mut call) {
                break outcome;
            }
        };
        assert_eq!(outcome.status, CallStatus::Failed);
        assert!(matches!(outcome.effect, Some(CallEffect::Written(_))));
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(released.load(Ordering::SeqCst));
    }

    /// Panics in `resolve` for the call with the id `resolve`, and in the release of `loud` with a `Loud` payload.
    /// Rewrites the input of `rewrite`.
    struct Fragile {
        releases: Arc<AtomicUsize>,
    }

    /// A handler that panics once polled.
    struct Panics {
        declared: Declared,
    }

    /// A handler whose future panics with a `Loud` payload once polled, and again when dropped.
    struct Breaks {
        declared: Declared,
    }

    /// A tool whose rules panic at every other check.
    struct Ruled {
        declared: Declared,
        checks: AtomicUsize,
    }

    /// A panic payload whose drop panics.
    struct Loud;

    struct Brittle;

    impl Drop for Loud {
        fn drop(&mut self) {
            panic!("The payload broke.");
        }
    }

    impl Future for Brittle {
        type Output = Result<Ran, Thrown>;

        fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
            std::panic::panic_any(Loud)
        }
    }

    impl Drop for Brittle {
        fn drop(&mut self) {
            panic!("The handle broke.");
        }
    }

    impl Tool<()> for Panics {
        fn descriptor(&self) -> &Declared {
            &self.declared
        }

        fn run(
            &self,
            _input: Value,
            _call: Invocation<()>,
        ) -> BoxFuture<'static, Result<Ran, Thrown>> {
            Box::pin(async { panic!("The disk is gone.") })
        }
    }

    impl Tool<()> for Breaks {
        fn descriptor(&self) -> &Declared {
            &self.declared
        }

        fn run(
            &self,
            _input: Value,
            _call: Invocation<()>,
        ) -> BoxFuture<'static, Result<Ran, Thrown>> {
            Box::pin(Brittle)
        }
    }

    impl Tool<()> for Ruled {
        fn descriptor(&self) -> &Declared {
            &self.declared
        }

        fn rules(&self) -> &[Rule] {
            if self.checks.fetch_add(1, Ordering::SeqCst).is_multiple_of(2) {
                panic!("No rules.");
            }
            &[]
        }

        fn run(
            &self,
            _input: Value,
            _call: Invocation<()>,
        ) -> BoxFuture<'static, Result<Ran, Thrown>> {
            written()
        }
    }

    impl HostPorts<(), ()> for Fragile {
        fn resolve(
            &self,
            envelope: &Envelope<()>,
        ) -> BoxFuture<'static, Result<Resolved<()>, Thrown>> {
            if envelope.id == "resolve" {
                panic!("No session.");
            }
            let loud = envelope.id == "loud";
            let releases = Arc::clone(&self.releases);
            Box::pin(std::future::ready(Ok(Resolved::Bound(Bound {
                context: (),
                cancel: None,
                release: Some(Box::new(move || {
                    releases.fetch_add(1, Ordering::SeqCst);
                    if loud {
                        std::panic::panic_any(Loud);
                    }
                })),
            }))))
        }

        fn around(
            &self,
            call: Admitted<(), ()>,
            next: Next<()>,
        ) -> BoxFuture<'static, Result<ToolOutcome, Thrown>> {
            let rewrite = (call.envelope.id == "rewrite").then(|| Value::Object(Record::new()));
            Box::pin(async move { Ok(next.run(rewrite, None).await) })
        }
    }

    /// A host over `Fragile`, its tools mounted, and its release count.
    fn fragile() -> (ToolHost<(), ()>, Arc<AtomicUsize>) {
        let releases = Arc::new(AtomicUsize::new(0));
        let host = ToolHost::new(HostOptions {
            ports: Arc::new(Fragile {
                releases: Arc::clone(&releases),
            }),
            max_input_bytes: None,
            on_change: None,
        });
        let declared = |name: &str| Declared {
            listing: listing(name),
            output_schema: Record::new(),
            read_only: None,
            slots: None,
        };
        let tools: Vec<Arc<dyn Tool<()>>> = vec![
            Arc::new(Panics {
                declared: declared("boom"),
            }),
            Arc::new(Breaks {
                declared: declared("brittle"),
            }),
            Arc::new(Ruled {
                declared: declared("ruled"),
                checks: AtomicUsize::new(0),
            }),
            Arc::new(Pending {
                declared: declared("write"),
                runs: Arc::default(),
            }),
        ];
        let mounted = host.mount(Mount {
            source: "test".to_owned(),
            tools,
            answered: Vec::new(),
            read_only: false,
        });
        assert!(mounted.is_ok());
        (host, releases)
    }

    /// Runs one call to its end.
    fn called(host: &ToolHost<(), ()>, id: &str, tool: &str) -> ToolOutcome {
        let given = Envelope {
            id: id.to_owned(),
            tool: tool.to_owned(),
            ..envelope()
        };
        let mut call = host.call(given, &CancelToken::new());
        loop {
            if let Poll::Ready(outcome) = poll_now(&mut call) {
                break outcome;
            }
        }
    }

    fn code(outcome: &ToolOutcome) -> Option<&str> {
        outcome.error.as_ref().map(|error| error.code.as_str())
    }

    #[test]
    fn a_panic_in_a_handler_or_a_port_answers_once_and_the_host_takes_the_next_call() {
        let (host, releases) = fragile();
        assert_eq!(code(&called(&host, "resolve", "write")), Some("hostFailed"));
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        assert_eq!(code(&called(&host, "c1", "boom")), Some("crashed"));
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert_eq!(called(&host, "c2", "write").status, CallStatus::Ok);
        assert_eq!(releases.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_panic_whose_payload_or_future_panics_again_on_drop_stays_in_the_host() {
        let (host, releases) = fragile();
        assert_eq!(code(&called(&host, "c1", "brittle")), Some("crashed"));
        assert_eq!(called(&host, "loud", "write").status, CallStatus::Ok);
        assert_eq!(releases.load(Ordering::SeqCst), 2);
        assert_eq!(called(&host, "c2", "write").status, CallStatus::Ok);
    }

    #[test]
    fn a_panic_in_a_tools_rules_answers_at_the_first_check_and_at_a_rewrite() {
        let (host, _) = fragile();
        assert_eq!(code(&called(&host, "c1", "ruled")), Some("hostFailed"));
        assert_eq!(code(&called(&host, "rewrite", "ruled")), Some("hostFailed"));
        assert_eq!(called(&host, "c2", "write").status, CallStatus::Ok);
    }

    #[test]
    fn a_dropped_call_still_releases() {
        let (host, released, _) = host(false);
        let mut call = host.call(envelope(), &CancelToken::new());
        assert!(poll_now(&mut call).is_pending());
        assert!(!released.load(Ordering::SeqCst));
        drop(call);
        assert!(released.load(Ordering::SeqCst));
    }
}
