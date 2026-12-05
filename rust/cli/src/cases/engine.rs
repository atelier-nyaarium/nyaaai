//! Composition root cases.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use nyaaai_agentic::codec::Codec;
use nyaaai_agentic::engine::{
    Attempt, CHAT, Call, Engine, EngineDeps, KINDS, KindDeps, KindField, Metered, Observer,
    Planned, ProviderKind, Resolved, SendError, compose_engine, metered_of, reply_text,
};
use nyaaai_agentic::health::health::Billing;
use nyaaai_agentic::kinds::fetcher::Aborted;
use nyaaai_agentic::models::view::unknown_view;
use nyaaai_agentic::provider::entry::KeyKind;
use nyaaai_agentic::provider::kind::{CatalogDeps, EntryCatalog, KindError};
use nyaaai_agentic::transport::{KeySource, Transport};
use nyaaai_contract::cancel::{CancelToken, Unsubscribe};
use nyaaai_contract::entry_keys::KeyAnswer;
use nyaaai_contract::fetch::{
    BudgetName, Fetch, FetchError, FetchRequest, FetchResponse, Method, Span,
};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::headers::header_of;
use nyaaai_contract::id::CountedIds;
use nyaaai_contract::json::{Object, Record, Value, stringify_json};
use nyaaai_contract::model_registry::ModelRegistry;
use nyaaai_contract::order::compare_text;
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shapes::model::{
    ModelRow, ModelStatus, ModelUse, ModelView, ModelViewPrice, Price, PriceTier,
};
use nyaaai_contract::shapes::provider::{
    Disposition, EntryFields, KeyState, KeyStateOk, Limits, ProviderEntry, ProviderKindName,
    ProviderPlan,
};
use nyaaai_contract::shapes::step::{ApiFacts, ApiFamily, Failure, NormalizedUsage, StepResult};
use nyaaai_contract::shapes::usage::CallTag;
use nyaaai_contract::time::Clock;
use nyaaai_testkit::cases::{Outcome, block_on, runtime};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
use nyaaai_testkit::scripted_ports::{
    HeldAnswer, ScriptedEntryKeys, ScriptedModelRegistry, ScriptedProviderList, ScriptedUsageSink,
};

use super::budget::changes_of;
use super::catalog::convert;
use super::entry::{listed, planted};
use super::lifecycle::{request, row_for, send_error};
use super::resolver::Body;
use super::shapes::*;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The store's answer, a key planted for the entry given.
pub(super) fn answer_of(held: &EngineStepKeyAnswer, entry: Option<&ProviderEntry>) -> KeyAnswer {
    match held {
        EngineStepKeyAnswer::Key(held) => planted(&held.key, held.bound_to.as_deref(), entry),
        EngineStepKeyAnswer::None(_) => KeyAnswer::None,
        EngineStepKeyAnswer::Refused(_) => KeyAnswer::Refused,
        EngineStepKeyAnswer::Unready(_) => KeyAnswer::Unready,
    }
}

pub(super) fn rows_of(keys: &[String]) -> Outcome<Vec<ModelRow>> {
    keys.iter().map(|key| row_for(key)).collect()
}

/// Merged reads may ask once or more.
fn distinct(seen: Vec<EngineRequest>) -> Vec<EngineRequest> {
    let mut held: Vec<EngineRequest> = Vec::new();
    for each in seen {
        if !held.contains(&each) {
            held.push(each);
        }
    }
    held.sort_by(|left, right| compare_text(&left.request, &right.request));
    held
}

////////////////////////////////
//  The network

/// Answers by method and URL; the next request can be held.
struct Net {
    replies: Record<Value>,
    /// Every sign of work that may lead to more.
    activity: Arc<AtomicU64>,
    open: AtomicUsize,
    crowded: AtomicBool,
    seen: Mutex<Vec<EngineRequest>>,
    hold: Mutex<Option<HeldAnswer>>,
}

/// A request until its answer, or its drop.
struct Open<'a>(&'a AtomicUsize);

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Fetch for Net {
    fn fetch(
        &self,
        request: FetchRequest,
        _cancel: CancelToken,
    ) -> BoxFuture<'_, Result<FetchResponse, FetchError>> {
        self.activity.fetch_add(1, Ordering::SeqCst);
        if self.open.fetch_add(1, Ordering::SeqCst) > 0 {
            self.crowded.store(true, Ordering::SeqCst);
        }
        let open = Open(&self.open);
        let method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
        };
        let line = format!("{method} {}", request.url);
        locked(&self.seen).push(EngineRequest {
            request: line.clone(),
            authorization: header_of(&request.headers, "authorization").map(str::to_owned),
            total_ms: request.budget.total_ms as i64,
        });
        let hold = locked(&self.hold).take();
        let kept = hold.map(|held| held.keep());
        Box::pin(async move {
            if let Some(kept) = kept {
                kept.await;
            }
            drop(open);
            let found = self.replies.get(&line);
            let body = found.map_or_else(
                || stringify_json(&Value::Object(Object::new())),
                stringify_json,
            );
            Ok(FetchResponse {
                status: if found.is_some() { 200 } else { 404 },
                headers: vec![("content-type".to_owned(), "application/json".to_owned())],
                chunks: Box::new(Body(Some(body.into_bytes()))),
            })
        })
    }
}

////////////////////////////////
//  The kinds

/// What the hosted catalogs say of each model, by kind and row key ("opencode openai/gpt-6-luna"), else by row key.
#[derive(Clone, Default)]
pub(super) struct Hosted {
    pub(super) prompt_limits: Record<i64>,
    /// Each price tier's first prompt token; a keyed model is priced.
    pub(super) prompt_tiers: Record<Vec<i64>>,
    pub(super) output_limits: Record<i64>,
    /// The binding's API family; a keyed model has bare facts.
    pub(super) apis: Record<ApiFamily>,
}

/// Every bound row, served as it is; only servers named by URL are listed over the network.
struct HostedCatalog {
    name: ProviderKindName,
    rows: Arc<ScriptedModelRegistry>,
    hosted: Hosted,
}

/// One and two dollars a million tokens, in every tier.
fn priced_at(tiers: &[i64]) -> ModelViewPrice {
    ModelViewPrice::Price(Price {
        prompt: (1.0, 1.0),
        completion: (2.0, 2.0),
        tiers: tiers
            .iter()
            .map(|min_prompt_tokens| PriceTier {
                min_prompt_tokens: *min_prompt_tokens as f64,
                prompt: 1.0,
                completion: 2.0,
                cache_read: None,
                cache_write: None,
                cache_write1h: None,
            })
            .collect(),
    })
}

impl EntryCatalog for HostedCatalog {
    fn views(
        &self,
        _use: ModelUse,
        _zdr_only: bool,
        _cancel: Option<&CancelToken>,
    ) -> BoxFuture<'_, Result<Vec<ModelView>, Aborted>> {
        Box::pin(async move {
            let rows = self.rows.rows();
            Ok(rows
                .iter()
                .filter(|row| row.bindings.get(self.name.as_str()).is_some())
                .map(|row| {
                    let named = format!("{} {}", self.name.as_str(), row.key);
                    let hosted = &self.hosted;
                    let keyed = |of: &Record<i64>| {
                        of.get(&named)
                            .or_else(|| of.get(&row.key))
                            .map(|held| *held as f64)
                    };
                    ModelView {
                        status: ModelStatus::Ok,
                        prompt_limit: keyed(&hosted.prompt_limits),
                        output_limit: keyed(&hosted.output_limits),
                        price: hosted
                            .prompt_tiers
                            .get(&named)
                            .or_else(|| hosted.prompt_tiers.get(&row.key))
                            .map(|tiers| priced_at(tiers)),
                        api: hosted
                            .apis
                            .get(&named)
                            .or_else(|| hosted.apis.get(&row.key))
                            .map(|family| ApiFacts {
                                family: *family,
                                structured: false,
                                choice: Vec::new(),
                                strict: false,
                                reasoning: None,
                                toggle: None,
                            }),
                        ..unknown_view(row)
                    }
                })
                .collect())
        })
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn arc_any(self: Arc<Self>) -> Arc<dyn std::any::Any + Send + Sync> {
        self
    }
}

/// What the script says of the kinds, and the catalogs they made.
pub(super) struct Script {
    states: Mutex<HashMap<&'static str, KeyState>>,
    catalogs: Mutex<Vec<Arc<dyn EntryCatalog>>>,
    registry: Arc<ScriptedModelRegistry>,
    hosted: Hosted,
}

impl Script {
    /// Every check passes until told otherwise.
    pub(super) fn new(registry: &Arc<ScriptedModelRegistry>, hosted: Hosted) -> Arc<Self> {
        Arc::new(Self {
            states: Mutex::default(),
            catalogs: Mutex::default(),
            registry: Arc::clone(registry),
            hosted,
        })
    }
}

/// The real kinds, each check and hosted catalog answered by the script.
pub(super) fn stubbed_kinds(script: &Arc<Script>) -> Vec<Arc<dyn ProviderKind>> {
    KINDS
        .iter()
        .map(|real| {
            Arc::new(Kind {
                real: Arc::clone(real),
                script: Arc::clone(script),
            }) as Arc<dyn ProviderKind>
        })
        .collect()
}

/// The real kind, with a scripted key check and a stub catalog for a hosted one.
struct Kind {
    real: Arc<dyn ProviderKind>,
    script: Arc<Script>,
}

impl KeyKind for Kind {
    fn kind(&self) -> ProviderKindName {
        self.real.kind()
    }

    fn label(&self) -> &str {
        self.real.label()
    }

    fn plans(&self) -> &[(ProviderPlan, &'static str)] {
        self.real.plans()
    }

    fn default_plan(&self) -> Option<ProviderPlan> {
        self.real.default_plan()
    }

    fn field(&self) -> KindField {
        self.real.field()
    }

    fn optional_key(&self) -> bool {
        self.real.optional_key()
    }
}

impl ProviderKind for Kind {
    fn address(&self, entry: &EntryFields) -> Option<String> {
        self.real.address(entry)
    }

    fn stats(&self) -> bool {
        self.real.stats()
    }

    fn check<'a>(
        &'a self,
        _entry: &'a EntryFields,
        _secret: Option<&'a str>,
        _deps: &'a KindDeps,
        _span: &'a Span,
    ) -> BoxFuture<'a, Result<KeyState, KindError>> {
        let state = locked(&self.script.states)
            .get(self.real.kind().as_str())
            .cloned()
            .unwrap_or(KeyState::Ok(KeyStateOk {
                usage: None,
                limit: None,
                models: None,
            }));
        Box::pin(async move { Ok(state) })
    }

    fn transport(
        &self,
        entry: &EntryFields,
        key: Arc<dyn KeySource>,
        deps: &KindDeps,
    ) -> Result<Arc<Transport>, String> {
        self.real.transport(entry, key, deps)
    }

    fn catalog(
        &self,
        entry: &ProviderEntry,
        transport: Arc<Transport>,
        deps: CatalogDeps,
    ) -> Arc<dyn EntryCatalog> {
        let made = match self.real.field() {
            KindField::Url => self.real.catalog(entry, transport, deps),
            KindField::Key => Arc::new(HostedCatalog {
                name: self.real.kind(),
                rows: Arc::clone(&self.script.registry),
                hosted: self.script.hosted.clone(),
            }),
        };
        locked(&self.script.catalogs).push(Arc::clone(&made));
        made
    }

    fn codec(
        &self,
        view: Option<&ModelView>,
        entry: &EntryFields,
        deps: &KindDeps,
    ) -> Box<dyn Codec> {
        self.real.codec(view, entry, deps)
    }

    fn failure(&self, failure: &Failure, view: Option<&ModelView>) -> Disposition {
        self.real.failure(failure, view)
    }

    fn has_limits(&self) -> bool {
        self.real.has_limits()
    }

    fn limits<'a>(
        &'a self,
        transport: &'a Transport,
        span: &'a Span,
    ) -> BoxFuture<'a, Option<Limits>> {
        self.real.limits(transport, span)
    }
}

////////////////////////////////
//  The call

struct Reply {
    tag: CallTag,
    cancel: CancelToken,
}

impl Call for Reply {
    type Value = StepResult;

    fn tag(&self) -> &CallTag {
        &self.tag
    }

    fn cancel(&self) -> &CancelToken {
        &self.cancel
    }

    fn send<'a>(
        &'a self,
        route: &'a Resolved,
        _first_token: &'a (dyn Fn() + Send + Sync),
    ) -> BoxFuture<'a, Result<StepResult, SendError>> {
        Box::pin(async move {
            let asked = request(&route.binding.id, route.zdr_only())?;
            route
                .transport
                .complete(&*route.codec, &asked, &self.cancel)
                .await
                .map_err(send_error)
        })
    }

    fn read(&self, value: &StepResult) -> Metered {
        metered_of(value)
    }

    fn usage(value: &StepResult) -> Option<&NormalizedUsage> {
        value.usage.as_ref()
    }
}

struct Quiet;

impl Observer for Quiet {}

async fn send(engine: &Engine, model: &str) -> Outcome<EngineStepOutSent> {
    let unserved = || EngineStepOutSent {
        entry: None,
        text: String::new(),
    };
    let Planned::Routes(routes) = engine.resolver.routes(model, &CHAT).await else {
        return Ok(unserved());
    };
    let call = Reply {
        tag: CallTag {
            feature: "chat".to_owned(),
            lane: None,
            folder: None,
        },
        cancel: CancelToken::new(),
    };
    let quiet: Arc<dyn Observer> = Arc::new(Quiet);
    let attempt = engine
        .lifecycle
        .run(&routes.candidates, &call, &quiet)
        .await
        .map_err(|error| error.to_string())?;
    Ok(match attempt {
        Attempt::Served { value, route } => EngineStepOutSent {
            entry: Some(route.entry.id.clone()),
            text: reply_text(&value),
        },
        Attempt::Failed { .. } => unserved(),
    })
}

////////////////////////////////
//  The run

/// Runs until nothing is left to run but what is held.
async fn settle(engine: &Engine, script: &Script, activity: &AtomicU64, hold: Option<&HeldAnswer>) {
    if let Some(hold) = hold {
        hold.asked().await;
    }
    loop {
        let before = activity.load(Ordering::SeqCst);
        engine.health.idle().await;
        engine.stats.idle().await;
        if hold.is_none() {
            engine.idle().await;
            let catalogs = locked(&script.catalogs).clone();
            for catalog in catalogs {
                catalog.idle().await;
            }
        }
        if activity.load(Ordering::SeqCst) == before {
            return;
        }
    }
}

/// Subscribes a listener that notes it was told, then does its part.
fn subscribe(
    engine: &Arc<Engine>,
    told: &Arc<Mutex<Vec<String>>>,
    listener: &EngineListener,
) -> Unsubscribe {
    let (weak, told) = (Arc::downgrade(engine), Arc::clone(told));
    let (name, does) = (listener.name.clone(), listener.does);
    engine.on_routes_changed(Box::new(move || {
        {
            let mut told = locked(&told);
            if !told.contains(&name) {
                told.push(name.clone());
            }
        }
        match does {
            EngineListenerDoes::Nothing => {}
            EngineListenerDoes::Throw => {
                std::panic::resume_unwind(Box::new("The listener failed."))
            }
            EngineListenerDoes::Dispose => {
                if let Some(engine) = weak.upgrade() {
                    engine.dispose();
                }
            }
        }
    }))
}

pub fn run(input: EngineRunInput) -> Outcome<EngineRunResult> {
    block_on(play(input))?
}

async fn play(input: EngineRunInput) -> Outcome<EngineRunResult> {
    let wheel = Arc::new(TimerWheel::new(input.start_ms));
    let list = Arc::new(ScriptedProviderList::new(input.entries.clone()));
    let keys = Arc::new(ScriptedEntryKeys::new());
    for (id, answer) in input.keys.iter() {
        let entry = input.entries.iter().find(|each| each.id == id);
        keys.set(id, answer_of(&convert(answer)?, entry));
    }
    let registry = Arc::new(ScriptedModelRegistry::empty());
    registry.set_rows(rows_of(&input.rows)?);
    let usage = Arc::new(ScriptedUsageSink::new());
    usage.set_ids(input.usage_ids.clone());
    usage.set_unfilled(input.unfilled.clone());

    let activity: Arc<AtomicU64> = Arc::default();
    let net = Arc::new(Net {
        replies: input.replies.clone(),
        activity: Arc::clone(&activity),
        open: AtomicUsize::new(0),
        crowded: AtomicBool::new(false),
        seen: Mutex::default(),
        hold: Mutex::default(),
    });
    let script = Script::new(&registry, Hosted::default());
    let host = KindDeps {
        runtime: runtime(),
        fetch: net.clone(),
        // The engine's scheduler replaces this one.
        scheduler: Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0)))),
        log: Arc::new(|_| {}),
        user_agent: "cases/1.0".to_owned(),
        base_url: None,
        budgets: None,
    };
    let mut budgets = Vec::new();
    for (name, change) in changes_of(input.budgets.as_ref()) {
        let name = BudgetName::of(name).ok_or_else(|| format!("No {name} budget."))?;
        budgets.push((name, change));
    }
    let engine = Arc::new(compose_engine(
        EngineDeps {
            runtime: runtime(),
            list: list.clone(),
            keys: keys.clone(),
            registry: registry.clone(),
            usage: usage.clone(),
            scheduler: Arc::new(FakeScheduler::new(Arc::clone(&wheel))),
            kind_deps: Arc::new(move |_| host.clone()),
            zdr_only: Arc::new(|| true),
            kinds: Some(stubbed_kinds(&script)),
            retry: None,
            budgets,
        },
        &CountedIds::new("gate-"),
    )?);
    let calls = usage.calls();
    let built = EngineRunResultBuilt {
        key_reads: keys.reads() as i64,
        usage_calls: (calls.record + calls.fill + calls.filled + calls.unfilled) as i64,
        requests: locked(&net.seen).len() as i64,
        timers: wheel.waiting().len() as i64,
    };

    let _watch = engine.health.on_change(Box::new({
        let activity = Arc::clone(&activity);
        move |_| {
            activity.fetch_add(1, Ordering::SeqCst);
        }
    }));
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let mut leave: HashMap<String, Unsubscribe> = HashMap::new();
    for listener in &input.listeners {
        leave.insert(listener.name.clone(), subscribe(&engine, &told, listener));
    }

    let mut hold: Option<HeldAnswer> = None;
    let mut steps = Vec::new();
    for step in &input.steps {
        locked(&told).clear();
        locked(&net.seen).clear();
        let filled = usage.fills().len();
        let mut sent = None;
        match step {
            EngineStep::Hold(held) => {
                hold = Some(match held.at {
                    EngineStepHoldAt::Request => {
                        let next = HeldAnswer::new();
                        *locked(&net.hold) = Some(next.clone());
                        next
                    }
                    EngineStepHoldAt::Unfilled => usage.hold_unfilled(),
                });
            }
            EngineStep::Start(_) => engine.start(),
            EngineStep::Send(held) => sent = Some(send(&engine, &held.model).await?),
            EngineStep::Check(held) => engine.health.check(&held.entry),
            EngineStep::Answers(held) => {
                locked(&script.states).insert(held.of.as_str(), held.state.clone());
            }
            EngineStep::Discover(held) => {
                let entry = listed(&*list, &held.entry)
                    .ok_or_else(|| format!("No entry {}.", held.entry))?;
                let route = engine
                    .resolver
                    .route(&entry)
                    .map_err(|error| error.to_string())?;
                route.catalog.rediscover();
            }
            EngineStep::List(held) => list.set(held.entries.clone()),
            EngineStep::Key(held) => {
                let entry = listed(&*list, &held.id);
                keys.set(&held.id, answer_of(&held.answer, entry.as_ref()));
            }
            EngineStep::Registry(held) => registry.set_rows(rows_of(&held.rows)?),
            EngineStep::Billed(held) => engine.health.billed(
                &held.entry,
                &Billing {
                    source: held.source.clone(),
                    allowance: None,
                    cost: None,
                },
                None,
                None,
            ),
            EngineStep::Advance(held) => {
                wheel.advance(held.ms as i64);
            }
            EngineStep::Release(_) => {
                if let Some(held) = hold.take() {
                    held.release();
                }
            }
            EngineStep::Leave(held) => {
                if let Some(off) = leave.remove(&held.name) {
                    off();
                }
            }
            EngineStep::Dispose(_) => engine.dispose(),
        }
        if !matches!(step, EngineStep::Hold(_)) {
            settle(&engine, &script, &activity, hold.as_ref()).await;
        }
        if net.crowded.load(Ordering::SeqCst) {
            return Err(format!(
                "step {} gave two calls the network at once",
                steps.len() + 1
            ));
        }
        let requests = distinct(locked(&net.seen).clone());
        steps.push(EngineStepOut {
            now_ms: wheel.now_ms(),
            told: locked(&told).clone(),
            sent,
            requests,
            keys: list
                .entries()
                .into_iter()
                .map(|entry| EngineStepOutKeysItem {
                    state: engine.health.status(&entry.id),
                    entry: entry.id,
                })
                .collect(),
            queued: engine
                .stats
                .queued()
                .into_iter()
                .map(|each| each.id)
                .collect(),
            fills: usage
                .fills()
                .into_iter()
                .skip(filled)
                .map(|(id, stats)| EngineStepOutFillsItem { id, stats })
                .collect(),
            restores: usage.unfilled_asks().len() as i64,
            timers: wheel.waiting().len() as i64,
        });
    }
    engine.dispose();
    Ok(EngineRunResult { built, steps })
}
