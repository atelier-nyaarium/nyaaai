//! The model core wired once over a host's ports, and what a host needs beside it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::task::{Context, Waker};

use nyaaai_contract::cancel::Unsubscribe;
use nyaaai_contract::entry_keys::EntryKeys;
use nyaaai_contract::fetch::{BudgetChange, BudgetName, budget_table};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::model_registry::ModelRegistry;
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shapes::health::{HealthChange, HealthChangeChangedItem};
use nyaaai_contract::shapes::provider::{KeyState, ProviderEntry, ProviderKindName};
use nyaaai_contract::time::Scheduler;
use nyaaai_contract::usage_sink::UsageSink;
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::health::health::{Gate, HealthDeps};
use crate::lifecycle::lifecycle::LifecycleDeps;
use crate::provider::keyring::{Keyring, KeyringDeps};
use crate::provider::resolver::{ResolveError, ResolverDeps};
use crate::settings::provider_edits::ProviderEditsDeps;
use crate::transport::KeyAuth;
use crate::usage::meter::{MeterDeps, provider_meter};
use crate::usage::stats::{ReadStats, StatsQueueDeps};

pub use crate::conversation::conversation::{
    Conversation, ConversationDeps, ConversationEngine, ConversationHost, open,
};
pub use crate::failure::{FailureExtra, failed};
#[cfg(feature = "http")]
pub use crate::fetch::ReqwestFetch;
pub use crate::health::health::ProviderHealth;
pub use crate::lifecycle::lifecycle::{
    Attempt, Call, Ended, Metered, Observer, RequestLifecycle, SendError, metered_of,
};
pub use crate::lifecycle::retry::RetryPolicy;
pub use crate::models::registry::registry_rows;
pub use crate::models::row_key::parse_row_key_text;
pub use crate::models::uses::CHAT;
pub use crate::provider::entry::{KindField, is_entry_id, parse_entry};
pub use crate::provider::incarnation::EntryRegistry;
pub use crate::provider::keyring::{VouchedRead, vouched_keys};
pub use crate::provider::kind::{KINDS, KindDeps, ProviderKind, kind_lines, provider_view};
pub use crate::provider::resolver::{ModelResolver, Planned, Resolved};
pub use crate::settings::model_details::{DetailRead, ModelDetails};
pub use crate::settings::model_edits::{
    EffortChange, ModelChange, PickChange, RecordPlan, add_model, edit_effort, edit_pick,
    edit_shown, edit_zdr_only, plan_record, remove_model,
};
pub use crate::settings::models::{
    EntryLabel, ModelOption, ModelPick, RecordView, Served, StoredPick, TableGroup, TableRow,
    TestVerdict, model_option, model_table, pick_of, reach_refusal, record_views, served_list,
    test_refusal, test_verdict,
};
pub use crate::settings::provider_edits::{
    EditError, KeyChange, ProviderChange, ProviderEdits, ProviderStorage, ProviderStore,
    StoredProviders,
};
pub use crate::settings::provider_file::{export_providers, import_providers};
pub use crate::settings::provider_list::Refusal;
pub use crate::settings::snapshot::{SnapshotParts, UseChoices, settings_snapshot};
pub use crate::settings::text::{RefusalAbout, RefusalCode, refusal_text, status_text};
pub use crate::step::{StepAssembler, reply_calls, reply_text};
pub use crate::transport::TransportError;
pub use crate::usage::meter::Meter;
pub use crate::usage::stats::StatsQueue;
pub use crate::usage::view::{UsageName, usage_view};

/// What only a host can give.
pub struct EngineDeps {
    /// Where everything the engine starts runs.
    pub runtime: Handle,
    /// Priority order; the first row of an id wins.
    pub list: Arc<dyn ProviderList>,
    pub keys: Arc<dyn EntryKeys>,
    pub registry: Arc<dyn ModelRegistry>,
    pub usage: Arc<dyn UsageSink>,
    /// The host's `Fetch` runs on it too.
    pub scheduler: Arc<dyn Scheduler>,
    /// Asked each time a part needs it; the engine's runtime, scheduler and budgets replace its own.
    pub kind_deps: Arc<dyn Fn(ProviderKindName) -> KindDeps + Send + Sync>,
    /// Read live.
    pub zdr_only: Arc<dyn Fn() -> bool + Send + Sync>,
    /// Default `KINDS`.
    pub kinds: Option<Vec<Arc<dyn ProviderKind>>>,
    pub retry: Option<RetryPolicy>,
    /// Changes to the presets, for every part; a refused one is `compose_engine`'s error.
    pub budgets: Vec<(BudgetName, BudgetChange)>,
}

type Listener = Arc<dyn Fn() + Send + Sync>;

/// What the hooks act on; each holds it weakly.
struct Core {
    runtime: Handle,
    list: Arc<dyn ProviderList>,
    keyring: Arc<Keyring>,
    kinds: Vec<Arc<dyn ProviderKind>>,
    kind_deps: Arc<dyn Fn(ProviderKindName) -> KindDeps + Send + Sync>,
    entries: Arc<EntryRegistry>,
    health: ProviderHealth,
    resolver: Arc<ModelResolver>,
    stats: StatsQueue,
    /// Copied before any call; a listener drops outside it.
    listeners: Mutex<Vec<(u64, Listener)>>,
    next: AtomicU64,
    unsubscribe: Mutex<Vec<Unsubscribe>>,
    /// Closed when the restore ends.
    restoring: Mutex<Option<watch::Receiver<()>>>,
    /// Restores and key changes so far.
    begun: AtomicU64,
    started: AtomicBool,
    disposed: AtomicBool,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A failure stays with the callee.
fn told(call: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(call));
}

impl Core {
    fn is_disposed(&self) -> bool {
        self.disposed.load(Ordering::SeqCst)
    }

    fn kind_of(&self, entry: &ProviderEntry) -> Option<&Arc<dyn ProviderKind>> {
        self.kinds.iter().find(|held| held.kind() == entry.kind)
    }

    /// The listed entry, when its kind has delayed stats.
    fn delayed(&self, id: Option<&str>) -> Option<ProviderEntry> {
        let entry = self.entries.incarnation(id?)?.entry();
        self.kind_of(&entry)?.stats().then_some(entry)
    }

    /// A listener may dispose the engine.
    fn changed(&self) {
        let held = locked(&self.listeners).clone();
        for (id, listener) in held {
            if self.is_disposed() {
                return;
            }
            let subscribed = locked(&self.listeners).iter().any(|(each, _)| *each == id);
            if subscribed {
                told(|| listener());
            }
        }
    }

    fn health_changed(&self, change: &HealthChange) {
        if self.is_disposed() || !change.changed.contains(&HealthChangeChangedItem::Key) {
            return;
        }
        self.begun.fetch_add(1, Ordering::SeqCst);
        if let Some(incarnation) = self.entries.incarnation(&change.entry)
            && matches!(self.health.status(&change.entry), KeyState::Ok(_))
        {
            // A server that answers is listed again.
            told(|| {
                if let Ok(route) = self.resolver.route(&incarnation.entry()) {
                    route.catalog.rediscover();
                }
            });
        }
        self.changed();
    }

    fn refreshed(&self, entry: &ProviderEntry) {
        // A server that listed its models answers.
        if self
            .kind_of(entry)
            .is_some_and(|kind| kind.field() == KindField::Url)
            && matches!(self.health.status(&entry.id), KeyState::Unreachable(_))
        {
            self.health.check(&entry.id);
        }
        self.changed();
    }
}

/// Reads a generation's stats through the serving entry's route.
fn read_of(core: Weak<Core>) -> ReadStats {
    Arc::new(move |id, path, span| {
        let route = core
            .upgrade()
            .and_then(|core| Some(core.resolver.route(&core.delayed(id.as_deref())?)))
            .unwrap_or_else(|| Err(ResolveError("The serving entry is gone.".to_owned())));
        Box::pin(async move {
            let transport = route.map_err(|error| error.to_string())?.transport;
            transport
                .get_json(&path, &span, &KeyAuth::Stored)
                .await
                .map_err(|error| error.to_string())
        })
    })
}

/// The wired parts; made by `compose_engine`, disposed when dropped.
pub struct Engine {
    pub entries: Arc<EntryRegistry>,
    pub health: ProviderHealth,
    pub resolver: Arc<ModelResolver>,
    pub stats: StatsQueue,
    pub meter: Arc<dyn Meter>,
    pub lifecycle: RequestLifecycle,
    core: Arc<Core>,
}

impl Engine {
    /// Runs the start-up effects once; answers at once.
    pub fn start(&self) {
        let core = &self.core;
        if core.is_disposed() || core.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let (running, restoring) = watch::channel(());
        *locked(&core.restoring) = Some(restoring);
        core.begun.fetch_add(1, Ordering::SeqCst);
        let (stats, weak) = (core.stats.clone(), Arc::downgrade(core));
        let mut restore: BoxFuture<'static, ()> = Box::pin(async move {
            let _running = running;
            let keep = |id: Option<&str>| {
                weak.upgrade()
                    .is_some_and(|core| core.delayed(id).is_some())
            };
            stats.restore(keep).await;
        });
        // The port is asked at the call.
        let _entered = core.runtime.enter();
        if restore
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
        {
            core.runtime.spawn(restore);
        }
    }

    /// Answers when no restore, key check or stats read is running.
    pub async fn idle(&self) {
        loop {
            let begun = self.core.begun.load(Ordering::SeqCst);
            let restoring = locked(&self.core.restoring).clone();
            if let Some(mut restoring) = restoring {
                while restoring.changed().await.is_ok() {}
            }
            self.health.idle().await;
            self.stats.idle().await;
            if begun == self.core.begun.load(Ordering::SeqCst) {
                return;
            }
        }
    }

    /// Edits of the engine's list, saved through `store`; `ids` names added entries.
    pub fn provider_edits(
        &self,
        store: Arc<dyn ProviderStore>,
        ids: Arc<dyn Ids + Send + Sync>,
    ) -> ProviderEdits {
        let core = &self.core;
        let weak = Arc::downgrade(core);
        ProviderEdits::new(ProviderEditsDeps {
            list: Arc::clone(&core.list),
            store,
            keyring: Arc::clone(&core.keyring),
            kinds: core.kinds.clone(),
            kind_deps: Arc::clone(&core.kind_deps),
            ids,
            recheck: Arc::new(move |id| {
                if let Some(core) = weak.upgrade() {
                    core.health.check(id);
                }
            }),
        })
    }

    /// Told at least once after a change, never how often; a listener holds the engine weakly.
    pub fn on_routes_changed(&self, listener: Box<dyn Fn() + Send + Sync>) -> Unsubscribe {
        let id = self.core.next.fetch_add(1, Ordering::SeqCst);
        let listener: Listener = Arc::from(listener);
        {
            let mut held = locked(&self.core.listeners);
            if !self.core.is_disposed() {
                held.push((id, Arc::clone(&listener)));
            }
        }
        let weak = Arc::downgrade(&self.core);
        Box::new(move || {
            let Some(core) = weak.upgrade() else {
                return;
            };
            let mut held = locked(&core.listeners);
            let gone = held
                .iter()
                .position(|(each, _)| *each == id)
                .map(|at| held.remove(at));
            drop(held);
            drop(gone);
        })
    }

    /// Tells no listener after; calls and runs are their caller's to cancel.
    pub fn dispose(&self) {
        let core = &self.core;
        if core.disposed.swap(true, Ordering::SeqCst) {
            return;
        }
        let listeners = std::mem::take(&mut *locked(&core.listeners));
        drop(listeners);
        let unsubscribe = std::mem::take(&mut *locked(&core.unsubscribe));
        for off in unsubscribe {
            off();
        }
        core.stats.dispose();
        core.resolver.dispose();
        core.health.dispose();
        core.entries.dispose();
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.dispose();
    }
}

/// Reads the list, subscribes and takes the gate's id; nothing else runs until `start` or a call.
pub fn compose_engine(d: EngineDeps, ids: &dyn Ids) -> Result<Engine, String> {
    let changes: Vec<(&str, BudgetChange)> = d
        .budgets
        .iter()
        .map(|(name, change)| (name.text(), *change))
        .collect();
    let budgets = budget_table(&changes)?;
    let kinds = d.kinds.unwrap_or_else(|| KINDS.clone());
    let kind_deps: Arc<dyn Fn(ProviderKindName) -> KindDeps + Send + Sync> = Arc::new({
        let (given, runtime) = (d.kind_deps, d.runtime.clone());
        let (scheduler, budgets) = (Arc::clone(&d.scheduler), budgets.clone());
        move |kind| KindDeps {
            runtime: runtime.clone(),
            scheduler: Arc::clone(&scheduler),
            budgets: Some(budgets.clone()),
            ..given(kind)
        }
    });
    let entries = Arc::new(EntryRegistry::new(Arc::clone(&d.list), &*d.keys));
    let keyring = Arc::new(Keyring::new(KeyringDeps {
        keys: Arc::clone(&d.keys),
        entries: Arc::clone(&entries),
        kinds: kinds.clone(),
        kind_deps: Arc::clone(&kind_deps),
    }));
    let health = ProviderHealth::new(
        HealthDeps {
            runtime: d.runtime.clone(),
            scheduler: Arc::clone(&d.scheduler),
            entries: Arc::clone(&entries),
            keys: d.keys,
            kinds: kinds.clone(),
            kind_deps: Arc::clone(&kind_deps),
            budgets: Some(budgets.clone()),
            pause_ms: None,
            max_pauses: None,
        },
        ids,
    );
    let core = Arc::new_cyclic(|weak: &Weak<Core>| Core {
        resolver: Arc::new(ModelResolver::new(ResolverDeps {
            entries: Arc::clone(&entries),
            keys: health.entry_keys(),
            registry: Arc::clone(&d.registry),
            kinds: kinds.clone(),
            kind_deps: Arc::clone(&kind_deps),
            zdr_only: d.zdr_only,
            refreshed: Some(Arc::new({
                let weak = weak.clone();
                move |entry| {
                    if let Some(core) = weak.upgrade() {
                        core.refreshed(entry);
                    }
                }
            })),
        })),
        stats: StatsQueue::new(StatsQueueDeps {
            runtime: d.runtime.clone(),
            scheduler: Arc::clone(&d.scheduler),
            usage: Arc::clone(&d.usage),
            read: read_of(weak.clone()),
            budgets: Some(budgets.clone()),
        }),
        runtime: d.runtime,
        list: Arc::clone(&d.list),
        keyring,
        kinds,
        kind_deps,
        entries,
        health,
        listeners: Mutex::default(),
        next: AtomicU64::new(0),
        unsubscribe: Mutex::default(),
        restoring: Mutex::default(),
        begun: AtomicU64::new(0),
        started: AtomicBool::new(false),
        disposed: AtomicBool::new(false),
    });
    let meter = provider_meter(MeterDeps {
        usage: d.usage,
        health: Arc::new(core.health.clone()),
        stats: Arc::new({
            let weak = Arc::downgrade(&core);
            move |id, generation_id, call| {
                let entry = call.entry.as_deref();
                if let Some(core) = weak.upgrade()
                    && core.delayed(entry).is_some()
                {
                    core.stats
                        .add(id, generation_id, Some(call.at as i64), entry);
                }
            }
        }),
    });
    let lifecycle = RequestLifecycle::new(LifecycleDeps {
        gate: Some(Arc::new(core.health.clone()) as Arc<dyn Gate>),
        meter: Some(Arc::clone(&meter)),
        retry: d.retry,
        scheduler: d.scheduler,
        budgets: Some(budgets),
    });
    let weak = Arc::downgrade(&core);
    let changed = move || {
        if let Some(core) = weak.upgrade() {
            core.changed();
        }
    };
    let weak = Arc::downgrade(&core);
    let unsubscribe = vec![
        // After the registry's own, so it is up to date.
        d.list.on_change(Box::new(changed.clone())),
        core.entries.on_key_change(Arc::new({
            let changed = changed.clone();
            move |_| changed()
        })),
        core.health.on_change(Box::new(move |change| {
            if let Some(core) = weak.upgrade() {
                core.health_changed(change);
            }
        })),
        d.registry.on_change(Box::new(changed)),
    ];
    *locked(&core.unsubscribe) = unsubscribe;
    Ok(Engine {
        entries: Arc::clone(&core.entries),
        health: core.health.clone(),
        resolver: Arc::clone(&core.resolver),
        stats: core.stats.clone(),
        meter,
        lifecycle,
        core,
    })
}

#[cfg(test)]
mod tests {
    use nyaaai_contract::id::CountedIds;
    use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
    use nyaaai_testkit::scripted_fetch::ScriptedFetch;
    use nyaaai_testkit::scripted_ports::{
        ScriptedEntryKeys, ScriptedModelRegistry, ScriptedProviderList, ScriptedUsageSink,
    };

    use super::*;

    #[test]
    fn the_last_owner_disposes_and_frees_the_engine_unstarted_and_with_a_route() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        let entry = ProviderEntry {
            id: "a".to_owned(),
            kind: ProviderKindName::Openrouter,
            label: "First".to_owned(),
            plan: None,
            url: None,
            extra_usage: None,
        };
        for routed in [false, true] {
            let scheduler = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0))));
            let deps = KindDeps {
                runtime: runtime.handle().clone(),
                fetch: Arc::new(ScriptedFetch::new(Vec::new(), Arc::clone(&scheduler))),
                scheduler: scheduler.clone(),
                log: Arc::new(|_| {}),
                user_agent: "tests/1.0".to_owned(),
                base_url: None,
                budgets: None,
            };
            let list = Arc::new(ScriptedProviderList::new(vec![entry.clone()]));
            let keys = Arc::new(ScriptedEntryKeys::new());
            let registry = Arc::new(ScriptedModelRegistry::empty());
            let usage = Arc::new(ScriptedUsageSink::new());
            let engine = compose_engine(
                EngineDeps {
                    runtime: runtime.handle().clone(),
                    list: list.clone(),
                    keys: keys.clone(),
                    registry: registry.clone(),
                    usage: usage.clone(),
                    scheduler,
                    kind_deps: Arc::new(move |_| deps.clone()),
                    zdr_only: Arc::new(|| true),
                    kinds: None,
                    retry: None,
                    budgets: Vec::new(),
                },
                &CountedIds::new("gate-"),
            )
            .expect("an engine");
            if routed {
                engine.resolver.route(&entry).expect("a route");
            }
            let entries = Arc::clone(&engine.entries);
            drop(engine);
            assert!(entries.incarnations().is_empty());
            drop(entries);
            let owners = [
                Arc::strong_count(&list),
                Arc::strong_count(&keys),
                Arc::strong_count(&registry),
                Arc::strong_count(&usage),
            ];
            assert_eq!(owners, [1; 4]);
        }
    }
}
