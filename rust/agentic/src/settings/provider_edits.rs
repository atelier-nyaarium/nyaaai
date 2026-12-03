//! Provider edits: typed fields are checked, then saved.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::fetch::{BudgetName, span};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::Ids;
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::provider::{
    EntryFields, KeyState, KeyStateChecking, KeyStateInsecure, KeyStateInvalid, KeyStateRejected,
    KeyStateUnreachable, ProviderEntry, ProviderKindName,
};
use nyaaai_contract::text::trim_text;
use tokio::runtime::Handle;
use tokio::sync::oneshot;

use super::provider_list::{
    EntryPatch, Planned, Refusal, add_entry, edit_entry, remove_entry, reorder_entries,
    set_extra_usage,
};
use super::provider_rows::AddFields;
use crate::provider::entry::{KindField, bound_key, key_binding_of, parse_entry};
use crate::provider::keyring::{KeyRead, Keyring, check_typed, fields_of};
use crate::provider::kind::{KindDeps, ProviderKind};

/// Why an edit did not answer saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    Refused(Refusal),
    /// The caller's token was cancelled in time; nothing is stored.
    Cancelled,
    /// The storage's failure, by its text.
    Failed(String),
}

impl From<Refusal> for EditError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<String> for EditError {
    fn from(error: String) -> Self {
        Self::Failed(error)
    }
}

/// A key stored before the list write, or removed after it.
#[derive(Clone, PartialEq, Eq)]
pub enum KeyChange {
    Store { id: String, text: String },
    Remove { id: String },
}

impl KeyChange {
    fn id(&self) -> &str {
        match self {
            Self::Store { id, .. } | Self::Remove { id } => id,
        }
    }
}

/// The stored list in, the next list out.
pub type Plan = Box<dyn Fn(&[ProviderEntry]) -> Planned + Send + Sync>;

pub struct ProviderChange {
    /// Planned once before the key store, again right before the write.
    pub plan: Plan,
    pub key: Option<KeyChange>,
}

pub trait ProviderStore: Send + Sync {
    /// One change at a time, in the order of the calls. A cancel or a dropped answer counts until the key store begins.
    fn apply(
        &self,
        change: ProviderChange,
        cancel: Option<&CancelToken>,
    ) -> BoxFuture<'static, Result<(), EditError>>;
}

/// A host's plain storage of the list and its keys; an `Err` is why it failed.
pub trait ProviderStorage: Send + Sync {
    /// Read fresh: another window may have written.
    fn entries(&self) -> BoxFuture<'_, Result<Vec<ProviderEntry>, String>>;

    fn write(&self, entries: Vec<ProviderEntry>) -> BoxFuture<'_, Result<(), String>>;

    fn store_key<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<(), String>>;

    fn remove_key<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<(), String>>;
}

/// Cancels once dropped.
struct Stop(CancelToken);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Work that outlives its answer; dropping the answer only cancels its token.
fn detached<F>(
    runtime: &Handle,
    cancel: Option<&CancelToken>,
    work: impl FnOnce(CancelToken) -> F,
) -> BoxFuture<'static, Result<(), EditError>>
where
    F: Future<Output = Result<(), EditError>> + Send + 'static,
{
    let token = cancel.map_or_else(CancelToken::new, CancelToken::child);
    let stop = Stop(token.clone());
    let task = runtime.spawn(work(token));
    Box::pin(async move {
        let _stop = stop;
        task.await
            .unwrap_or_else(|_| Err("The change did not finish.".to_owned().into()))
    })
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The store over a host's plain storage.
pub struct StoredProviders {
    runtime: Handle,
    storage: Arc<dyn ProviderStorage>,
    /// Closed when the last change asked for ends.
    tail: Mutex<Option<oneshot::Receiver<()>>>,
}

impl StoredProviders {
    /// Changes run on `runtime`.
    pub fn new(runtime: Handle, storage: Arc<dyn ProviderStorage>) -> Self {
        Self {
            runtime,
            storage,
            tail: Mutex::new(None),
        }
    }
}

impl ProviderStore for StoredProviders {
    fn apply(
        &self,
        change: ProviderChange,
        cancel: Option<&CancelToken>,
    ) -> BoxFuture<'static, Result<(), EditError>> {
        let (turn, ended) = oneshot::channel::<()>();
        let before = locked(&self.tail).replace(ended);
        let storage = Arc::clone(&self.storage);
        detached(&self.runtime, cancel, |token| async move {
            let _turn = turn;
            if let Some(before) = before {
                let _ = before.await;
            }
            run(&*storage, &change, &token).await
        })
    }
}

async fn run(
    storage: &dyn ProviderStorage,
    change: &ProviderChange,
    cancel: &CancelToken,
) -> Result<(), EditError> {
    (change.plan)(&storage.entries().await?)?;
    if cancel.is_cancelled() {
        return Err(EditError::Cancelled);
    }
    let outcome = save(storage, change).await;
    match (&outcome, &change.key) {
        (Ok(()), Some(KeyChange::Remove { id })) => storage.remove_key(id).await?,
        (Err(EditError::Refused(_)), Some(key)) => drop_unlisted(storage, key).await?,
        (Err(_), Some(key)) => {
            let _ = drop_unlisted(storage, key).await;
        }
        _ => {}
    }
    outcome
}

async fn save(storage: &dyn ProviderStorage, change: &ProviderChange) -> Result<(), EditError> {
    if let Some(KeyChange::Store { id, text }) = &change.key {
        storage.store_key(id, text).await?;
    }
    let stored = storage.entries().await?;
    let next = (change.plan)(&stored)?;
    if next != stored {
        storage.write(next).await?;
    }
    Ok(())
}

/// A failed write may have landed.
async fn drop_unlisted(storage: &dyn ProviderStorage, key: &KeyChange) -> Result<(), String> {
    let listed = storage.entries().await?;
    if listed.iter().all(|entry| entry.id != key.id()) {
        storage.remove_key(key.id()).await?;
    }
    Ok(())
}

pub struct ProviderEditsDeps {
    pub list: Arc<dyn ProviderList>,
    pub store: Arc<dyn ProviderStore>,
    pub keyring: Arc<Keyring>,
    pub kinds: Vec<Arc<dyn ProviderKind>>,
    /// An edit's save runs on its kind's `runtime`.
    pub kind_deps: Arc<dyn Fn(ProviderKindName) -> KindDeps + Send + Sync>,
    /// Names new entries.
    pub ids: Arc<dyn Ids + Send + Sync>,
    /// Checks a saved entry again.
    pub recheck: Arc<dyn Fn(&str) + Send + Sync>,
}

/// Any valid id; only the fields are read.
const PROBE_ID: &str = "new";

/// Each edit takes its turn at the store as it is saved.
pub struct ProviderEdits {
    d: ProviderEditsDeps,
}

impl ProviderEdits {
    pub fn new(deps: ProviderEditsDeps) -> Self {
        Self { d: deps }
    }

    pub async fn add(
        &self,
        typed: &AddFields,
        cancel: &CancelToken,
    ) -> Result<ProviderEntry, EditError> {
        let (probe, secret) = self.read(typed).ok_or(Refusal::Invalid)?;
        let fields = fields_of(&probe);
        self.check(&fields, secret, cancel).await?;
        let entry = ProviderEntry {
            id: self.d.ids.new_id(),
            ..probe
        };
        let key = secret
            .and_then(|secret| bound_key(&fields, secret, &self.d.kinds))
            .map(|text| KeyChange::Store {
                id: entry.id.clone(),
                text,
            });
        let added = entry.clone();
        let plan = Box::new(move |stored: &[ProviderEntry]| add_entry(stored, &added));
        let change = ProviderChange { plan, key };
        self.d.store.apply(change, Some(cancel)).await?;
        Ok(entry)
    }

    /// An address that rejects the key is saved.
    pub async fn edit_url(
        &self,
        id: &str,
        typed: &str,
        cancel: &CancelToken,
    ) -> Result<(), EditError> {
        let entry = self.listed(id)?;
        let url = trim_text(typed);
        let by_url = self
            .kind_of(entry.kind)
            .is_some_and(|kind| kind.field() == KindField::Url);
        if url.is_empty() || !by_url {
            return Err(Refusal::Invalid.into());
        }
        let patch = EntryPatch {
            kind: Some(entry.kind),
            url: Some(url.to_owned()),
            ..EntryPatch::default()
        };
        let edited = ProviderEntry {
            url: patch.url.clone(),
            ..entry
        };
        let edited = parse_entry(&edited.encode()).ok_or(Refusal::Invalid)?;
        let key = match self.d.keyring.read(&edited).await {
            KeyRead::Insecure => return Err(Refusal::Insecure.into()),
            KeyRead::Key { key, .. } => Some(key),
            _ => None,
        };
        match self
            .check(&fields_of(&edited), key.as_deref(), cancel)
            .await
        {
            Ok(()) | Err(EditError::Refused(Refusal::Rejected)) => {}
            Err(error) => return Err(error),
        }
        let held = id.to_owned();
        let plan = Box::new(move |stored: &[ProviderEntry]| edit_entry(stored, &held, &patch));
        let change = ProviderChange { plan, key: None };
        self.saved(&edited, change, cancel).await
    }

    /// Checked at the entry's own address.
    pub async fn edit_key(
        &self,
        id: &str,
        typed: &str,
        cancel: &CancelToken,
    ) -> Result<(), EditError> {
        let entry = self.listed(id)?;
        let fields = fields_of(&entry);
        let kinds = self.d.kinds.clone();
        let secret = trim_text(typed);
        let text = bound_key(&fields, secret, &kinds)
            .filter(|_| !secret.is_empty())
            .ok_or(Refusal::Invalid)?;
        self.check(&fields, Some(secret), cancel).await?;
        let binding = key_binding_of(&fields, &kinds);
        let held = id.to_owned();
        let plan = Box::new(move |stored: &[ProviderEntry]| {
            let now = stored
                .iter()
                .find(|each| each.id == held)
                .ok_or(Refusal::Missing)?;
            if key_binding_of(&fields_of(now), &kinds) == binding {
                Ok(stored.to_vec())
            } else {
                Err(Refusal::Changed)
            }
        });
        let key = Some(KeyChange::Store {
            id: id.to_owned(),
            text,
        });
        self.saved(&entry, ProviderChange { plan, key }, cancel)
            .await
    }

    pub fn extra_usage(&self, id: &str, on: bool) -> BoxFuture<'static, Result<(), EditError>> {
        let id = id.to_owned();
        self.apply(
            Box::new(move |stored| set_extra_usage(stored, &id, on)),
            None,
        )
    }

    /// An id no longer listed still loses its key.
    pub fn remove(&self, id: &str) -> BoxFuture<'static, Result<(), EditError>> {
        let id = id.to_owned();
        let key = KeyChange::Remove { id: id.clone() };
        self.apply(
            Box::new(move |stored| Ok(remove_entry(stored, &id))),
            Some(key),
        )
    }

    /// `ids` as the person saw them.
    pub fn reorder(&self, ids: &[String]) -> BoxFuture<'static, Result<(), EditError>> {
        let ids = ids.to_vec();
        self.apply(
            Box::new(move |stored| Ok(reorder_entries(stored, &ids))),
            None,
        )
    }

    fn apply(
        &self,
        plan: Plan,
        key: Option<KeyChange>,
    ) -> BoxFuture<'static, Result<(), EditError>> {
        self.d.store.apply(ProviderChange { plan, key }, None)
    }

    fn kind_of(&self, name: ProviderKindName) -> Option<&Arc<dyn ProviderKind>> {
        self.d.kinds.iter().find(|held| held.kind() == name)
    }

    fn listed(&self, id: &str) -> Result<ProviderEntry, Refusal> {
        self.d
            .list
            .entries()
            .into_iter()
            .find(|entry| entry.id == id)
            .ok_or(Refusal::Missing)
    }

    /// An unchanged value changes nothing health sees; a dropped answer is rechecked too.
    fn saved(
        &self,
        entry: &ProviderEntry,
        change: ProviderChange,
        cancel: &CancelToken,
    ) -> BoxFuture<'static, Result<(), EditError>> {
        let runtime = (self.d.kind_deps)(entry.kind).runtime;
        let (id, recheck) = (entry.id.clone(), Arc::clone(&self.d.recheck));
        detached(&runtime, Some(cancel), |token| {
            let applied = self.d.store.apply(change, Some(&token));
            async move {
                applied.await?;
                recheck(&id);
                Ok(())
            }
        })
    }

    /// The typed fields as an entry, and the key they carry.
    fn read<'a>(&self, typed: &'a AddFields) -> Option<(ProviderEntry, Option<&'a str>)> {
        let kind = self.kind_of(typed.kind)?;
        let plan = kind
            .plans()
            .iter()
            .find(|(plan, _)| Some(*plan) == typed.plan);
        let url = trim_text(typed.url.as_deref().unwrap_or_default());
        let secret = trim_text(typed.secret.as_deref().unwrap_or_default());
        let keyed = kind.field() == KindField::Key;
        if keyed && secret.is_empty() {
            return None;
        }
        let label = match trim_text(&typed.label) {
            "" => plan.map_or(kind.label(), |(_, label)| label),
            label => label,
        };
        let entry = ProviderEntry {
            id: PROBE_ID.to_owned(),
            kind: typed.kind,
            label: label.to_owned(),
            plan: plan.map(|(plan, _)| *plan),
            url: (!keyed && !url.is_empty()).then(|| url.to_owned()),
            extra_usage: None,
        };
        let carried = !secret.is_empty() && (keyed || kind.optional_key());
        Some((parse_entry(&entry.encode())?, carried.then_some(secret)))
    }

    /// Passes when the kind accepts.
    async fn check(
        &self,
        fields: &EntryFields,
        secret: Option<&str>,
        cancel: &CancelToken,
    ) -> Result<(), EditError> {
        let deps = (self.d.kind_deps)(fields.kind);
        let budgets = deps.budgets.clone().unwrap_or_default();
        let limit = span(
            &deps.scheduler,
            budgets.get(BudgetName::KeyCheck),
            Some(cancel),
        );
        let state = check_typed(&self.d.kinds, fields, secret, &deps, &limit).await;
        limit.clear();
        if cancel.is_cancelled() {
            return Err(EditError::Cancelled);
        }
        Err(match state {
            Ok(KeyState::Ok(_)) => return Ok(()),
            Ok(KeyState::Insecure(_)) => Refusal::Insecure,
            Ok(KeyState::Rejected(_) | KeyState::None(_)) => Refusal::Rejected,
            _ => Refusal::Unreachable,
        }
        .into())
    }
}

fn state_of(error: &EditError) -> KeyState {
    match error {
        EditError::Refused(Refusal::Rejected) => KeyState::Rejected(KeyStateRejected {}),
        EditError::Refused(Refusal::Insecure) => KeyState::Insecure(KeyStateInsecure {}),
        EditError::Refused(Refusal::Invalid | Refusal::Changed | Refusal::Missing) => {
            KeyState::Invalid(KeyStateInvalid {})
        }
        _ => KeyState::Unreachable(KeyStateUnreachable {}),
    }
}

#[derive(Default)]
struct Shown {
    state: Option<KeyState>,
    added: Option<String>,
}

/// One page's add line: checking, then any refusal.
pub struct AddLine {
    edits: Arc<ProviderEdits>,
    changed: Box<dyn Fn() + Send + Sync>,
    cancel: CancelToken,
    shown: Mutex<Shown>,
}

impl AddLine {
    pub fn new(edits: Arc<ProviderEdits>, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        Self {
            edits,
            changed,
            cancel: CancelToken::new(),
            shown: Mutex::default(),
        }
    }

    /// None before any add and once added.
    pub fn state(&self) -> Option<KeyState> {
        locked(&self.shown).state.clone()
    }

    /// The last add's entry.
    pub fn added(&self) -> Option<String> {
        locked(&self.shown).added.clone()
    }

    pub fn checking(&self) -> bool {
        matches!(locked(&self.shown).state, Some(KeyState::Checking(_)))
    }

    /// Ignored while an add is checking; run it to its end.
    pub async fn add(&self, typed: &AddFields) {
        {
            let mut shown = locked(&self.shown);
            if matches!(shown.state, Some(KeyState::Checking(_))) {
                return;
            }
            shown.state = Some(KeyState::Checking(KeyStateChecking {}));
        }
        (self.changed)();
        let outcome = self.edits.add(typed, &self.cancel).await;
        if self.cancel.is_cancelled() {
            return;
        }
        {
            let mut shown = locked(&self.shown);
            match outcome {
                Ok(entry) => {
                    shown.state = None;
                    shown.added = Some(entry.id);
                }
                Err(error) => shown.state = Some(state_of(&error)),
            }
        }
        (self.changed)();
    }

    pub fn dispose(&self) {
        self.cancel.cancel();
    }
}

#[cfg(test)]
mod tests {
    use nyaaai_testkit::scripted_ports::HeldAnswer;

    use super::*;

    /// Keeps each key store back.
    #[derive(Default)]
    struct Slow {
        hold: HeldAnswer,
        log: Mutex<Vec<String>>,
    }

    impl Slow {
        fn note(&self, line: String) -> BoxFuture<'_, Result<(), String>> {
            locked(&self.log).push(line);
            Box::pin(async { Ok(()) })
        }
    }

    impl ProviderStorage for Slow {
        fn entries(&self) -> BoxFuture<'_, Result<Vec<ProviderEntry>, String>> {
            Box::pin(async { Ok(Vec::new()) })
        }

        fn write(&self, entries: Vec<ProviderEntry>) -> BoxFuture<'_, Result<(), String>> {
            self.note(format!("write {}", entries[0].id))
        }

        fn store_key<'a>(&'a self, id: &'a str, _: &'a str) -> BoxFuture<'a, Result<(), String>> {
            Box::pin(async move {
                self.hold.keep().await;
                self.note(format!("store {id}")).await
            })
        }

        fn remove_key<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<(), String>> {
            self.note(format!("remove {id}"))
        }
    }

    fn adding(id: &str, keyed: bool) -> ProviderChange {
        let entry = ProviderEntry {
            id: id.to_owned(),
            kind: ProviderKindName::Ollama,
            label: "Made up".to_owned(),
            plan: None,
            url: None,
            extra_usage: None,
        };
        ProviderChange {
            plan: Box::new(move |stored| add_entry(stored, &entry)),
            key: keyed.then(|| KeyChange::Store {
                id: id.to_owned(),
                text: "fake".to_owned(),
            }),
        }
    }

    #[test]
    fn a_dropped_answer_ends_only_a_change_not_begun() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let storage = Arc::new(Slow::default());
        let store = StoredProviders::new(runtime.handle().clone(), storage.clone());
        runtime.block_on(async {
            let begun = store.apply(adding("one", true), None);
            let waiting = store.apply(adding("two", true), None);
            let last = store.apply(adding("three", false), None);
            storage.hold.asked().await;
            drop((begun, waiting));
            tokio::task::yield_now().await;
            assert!(locked(&storage.log).is_empty());
            storage.hold.release();
            assert_eq!(last.await, Ok(()));
        });
        assert_eq!(
            *locked(&storage.log),
            ["store one", "write one", "write three"]
        );
    }
}
