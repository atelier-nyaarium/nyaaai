//! Provider settings cases.

use std::collections::{BTreeMap, VecDeque};
use std::future::{Future, ready};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use nyaaai_agentic::codec::Codec;
use nyaaai_agentic::provider::entry::{KeyKind, KindField, bound_key, read_bound_key};
use nyaaai_agentic::provider::incarnation::EntryRegistry;
use nyaaai_agentic::provider::keyring::{Keyring, KeyringDeps};
use nyaaai_agentic::provider::kind::{
    CatalogDeps, EntryCatalog, KINDS, KindDeps, KindError, ProviderKind,
};
use nyaaai_agentic::settings::provider_edits::{
    AddLine, EditError, ProviderEdits, ProviderEditsDeps, ProviderStorage, StoredProviders,
};
use nyaaai_agentic::settings::provider_file::{export_providers, import_providers};
use nyaaai_agentic::settings::provider_list::{
    EntryPatch, Planned, Refusal, add_entry, edit_entry, remove_entry, reorder_entries,
    set_extra_usage,
};
use nyaaai_agentic::settings::provider_rows::{
    self as rows, AddFields, AddTyped, RowAction, StateText, Tone, provider_row,
};
use nyaaai_agentic::transport::{KeySource, Transport};
use nyaaai_contract::cancel::{CancelToken, Unsubscribe};
use nyaaai_contract::entry_keys::{EntryKeys, KeyAnswer};
use nyaaai_contract::fetch::Span;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::CountedIds;
use nyaaai_contract::json::Record;
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shapes::model::ModelView;
use nyaaai_contract::shapes::provider::{
    Disposition, EntryFields, KeyState, ProviderEntry, ProviderKindName, ProviderPlan,
};
use nyaaai_contract::shapes::step::Failure;
use nyaaai_testkit::cases::{Outcome, block_on, runtime};
use nyaaai_testkit::scripted_ports::ScriptedProviderList;

use crate::cases::local::net_of;
use crate::cases::shapes::*;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

////////////////////////////////
//  Rows and the add form

fn state_text(held: StateText) -> EntryStateText {
    EntryStateText {
        tone: held.tone.map(|tone| match tone {
            Tone::Ok => EntryStateTextTone::Ok,
            Tone::Warn => EntryStateTextTone::Warn,
            Tone::Bad => EntryStateTextTone::Bad,
        }),
        text: held.text,
    }
}

fn action(held: RowAction) -> EntryRowResultRowsItemActionsItem {
    match held {
        RowAction::Balance => EntryRowResultRowsItemActionsItem::Balance,
        RowAction::ExtraUsage => EntryRowResultRowsItemActionsItem::ExtraUsage,
        RowAction::EditUrl => EntryRowResultRowsItemActionsItem::EditUrl,
        RowAction::EditKey => EntryRowResultRowsItemActionsItem::EditKey,
        RowAction::Remove => EntryRowResultRowsItemActionsItem::Remove,
    }
}

pub fn row(input: EntryRowInput) -> Outcome<EntryRowResult> {
    let rows = input.views.iter().map(|view| {
        let row = provider_row(view, &input.lines);
        EntryRowResultRowsItem {
            kind_label: row.kind_label,
            label: row.label,
            state: state_text(row.state),
            facts: row.facts,
            extra_usage: row.extra_usage,
            actions: row.actions.into_iter().map(action).collect(),
        }
    });
    Ok(EntryRowResult {
        rows: rows.collect(),
    })
}

pub fn add_state(input: EntryAddStateInput) -> Outcome<EntryAddStateResult> {
    Ok(EntryAddStateResult {
        states: input
            .states
            .iter()
            .map(|state| state_text(rows::add_state(state.as_ref())))
            .collect(),
    })
}

pub fn add_draft(input: EntryAddDraftInput) -> Outcome<EntryAddDraftResult> {
    let drafts = input.rows.into_iter().map(|held| {
        let typed = AddTyped {
            label: held.typed.label,
            value: held.typed.value,
            key: held.typed.key,
            checking: held.typed.checking,
        };
        let draft = rows::add_draft(&held.line, &typed);
        EntryAddDraftResultDraftsItem {
            ready: draft.ready,
            fields: EntryAddFields {
                kind: draft.fields.kind,
                plan: draft.fields.plan,
                label: draft.fields.label,
                url: draft.fields.url,
                secret: draft.fields.secret,
            },
        }
    });
    Ok(EntryAddDraftResult {
        drafts: drafts.collect(),
    })
}

////////////////////////////////
//  The list and its file

fn refusal(held: Refusal) -> Option<EntryRefusal> {
    EntryRefusal::parse(held.as_str())
}

pub fn change(input: EntryChangeInput) -> Outcome<EntryChangeResult> {
    let stored = &input.stored;
    let results = input.changes.into_iter().map(|change| {
        let planned: Planned = match change {
            EntryChangeInputChangesItem::Add(held) => add_entry(stored, &held.entry),
            EntryChangeInputChangesItem::Edit(held) => {
                let patch = EntryPatch {
                    kind: held.patch.kind,
                    plan: held.patch.plan,
                    label: held.patch.label,
                    url: held.patch.url,
                };
                edit_entry(stored, &held.id, &patch)
            }
            EntryChangeInputChangesItem::ExtraUsage(held) => {
                set_extra_usage(stored, &held.id, held.on)
            }
            EntryChangeInputChangesItem::Remove(held) => Ok(remove_entry(stored, &held.id)),
            EntryChangeInputChangesItem::Reorder(held) => Ok(reorder_entries(stored, &held.ids)),
        };
        EntryChangeResultResultsItem {
            refused: planned.as_ref().err().copied().and_then(refusal),
            entries: planned.ok(),
        }
    });
    Ok(EntryChangeResult {
        results: results.collect(),
    })
}

pub fn export_file(input: EntryExportFileInput) -> Outcome<EntryExportFileResult> {
    Ok(EntryExportFileResult {
        text: export_providers(&input.entries),
    })
}

pub fn import_file(input: EntryImportFileInput) -> Outcome<EntryImportFileResult> {
    let results = input.files.iter().map(|text| {
        let planned = import_providers(&input.stored, text, &CountedIds::new("new-"));
        EntryImportFileResultResultsItem {
            refused: planned.as_ref().err().copied().and_then(refusal),
            entries: planned.ok(),
        }
    });
    Ok(EntryImportFileResult {
        results: results.collect(),
    })
}

////////////////////////////////
//  Edits

type Act = Box<dyn FnOnce() -> BoxFuture<'static, ()> + Send>;

/// Each is taken once.
#[derive(Default)]
struct Next {
    check: Option<Act>,
    key: Option<Act>,
    fails: Option<EntryWriteFails>,
}

/// The list, the checks' answers and a store that records.
struct Desk {
    entries: Mutex<Vec<ProviderEntry>>,
    keys: Mutex<BTreeMap<String, String>>,
    states: Mutex<VecDeque<KeyState>>,
    next: Mutex<Next>,
    log: Mutex<Vec<String>>,
    checks: Mutex<Vec<EntryEditsResultChecksItem>>,
    rechecked: Mutex<Vec<String>>,
}

impl ProviderList for Desk {
    fn entries(&self) -> Vec<ProviderEntry> {
        locked(&self.entries).clone()
    }

    fn on_change(&self, _listener: Box<dyn Fn() + Send + Sync>) -> Unsubscribe {
        Box::new(|| {})
    }
}

impl EntryKeys for Desk {
    fn get(&self, id: &str) -> BoxFuture<'_, KeyAnswer> {
        let text = locked(&self.keys).get(id).cloned().unwrap_or_default();
        Box::pin(ready(read_bound_key(&text)))
    }

    fn on_change(&self, _listener: Box<dyn Fn(&str) + Send + Sync>) -> Unsubscribe {
        Box::new(|| {})
    }
}

impl ProviderStorage for Desk {
    fn entries(&self) -> BoxFuture<'_, Result<Vec<ProviderEntry>, String>> {
        Box::pin(ready(Ok(locked(&self.entries).clone())))
    }

    fn write(&self, entries: Vec<ProviderEntry>) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            let fails = locked(&self.next).fails.take();
            if fails == Some(EntryWriteFails::Unwritten) {
                return Err("Not written.".to_owned());
            }
            let ids: Vec<&str> = entries.iter().map(|entry| entry.id.as_str()).collect();
            locked(&self.log).push(format!("list {}", ids.join(" ")));
            *locked(&self.entries) = entries;
            match fails {
                None => Ok(()),
                Some(_) => Err("Written, then failed.".to_owned()),
            }
        })
    }

    fn store_key<'a>(&'a self, id: &'a str, text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let act = locked(&self.next).key.take();
            if let Some(act) = act {
                act().await;
            }
            locked(&self.keys).insert(id.to_owned(), text.to_owned());
            locked(&self.log).push(format!("store {id}"));
            Ok(())
        })
    }

    fn remove_key<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            locked(&self.keys).remove(id);
            locked(&self.log).push(format!("remove {id}"));
            Ok(())
        })
    }
}

/// A real kind whose checks the desk answers.
struct Checked {
    real: Arc<dyn ProviderKind>,
    desk: Arc<Desk>,
}

impl KeyKind for Checked {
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

impl ProviderKind for Checked {
    fn address(&self, entry: &EntryFields) -> Option<String> {
        self.real.address(entry)
    }

    fn check<'a>(
        &'a self,
        entry: &'a EntryFields,
        secret: Option<&'a str>,
        _deps: &'a KindDeps,
        _span: &'a Span,
    ) -> BoxFuture<'a, Result<KeyState, KindError>> {
        Box::pin(async move {
            locked(&self.desk.checks).push(EntryEditsResultChecksItem {
                url: entry.url.clone(),
                key: secret.map(str::to_owned),
            });
            let state = locked(&self.desk.states).pop_front();
            let state = state.ok_or_else(|| KindError::Message("No state left.".to_owned()))?;
            let act = locked(&self.desk.next).check.take();
            if let Some(act) = act {
                act().await;
            }
            Ok(state)
        })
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
        self.real.catalog(entry, transport, deps)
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
}

/// Edits over a desk holding the entries and their keys.
fn desk_of(
    entries: Vec<ProviderEntry>,
    keys: &Record<String>,
    states: Vec<KeyState>,
) -> (Arc<Desk>, Arc<ProviderEdits>) {
    let texts = entries.iter().filter_map(|entry| {
        let fields = EntryFields {
            kind: entry.kind,
            label: entry.label.clone(),
            plan: entry.plan,
            url: entry.url.clone(),
            extra_usage: entry.extra_usage,
        };
        let text = bound_key(&fields, keys.get(&entry.id)?, &KINDS)?;
        Some((entry.id.clone(), text))
    });
    let desk = Arc::new(Desk {
        keys: Mutex::new(texts.collect()),
        entries: Mutex::new(entries.clone()),
        states: Mutex::new(states.into()),
        next: Mutex::default(),
        log: Mutex::default(),
        checks: Mutex::default(),
        rechecked: Mutex::default(),
    });
    let kinds: Vec<Arc<dyn ProviderKind>> = KINDS
        .iter()
        .map(|real| {
            Arc::new(Checked {
                real: Arc::clone(real),
                desk: Arc::clone(&desk),
            }) as Arc<dyn ProviderKind>
        })
        .collect();
    let deps = net_of(0, &[]).deps;
    let kind_deps: Arc<dyn Fn(ProviderKindName) -> KindDeps + Send + Sync> =
        Arc::new(move |_| deps.clone());
    let listed = Arc::new(ScriptedProviderList::new(entries));
    let keyring = Keyring::new(KeyringDeps {
        keys: desk.clone(),
        entries: Arc::new(EntryRegistry::new(listed, &*desk)),
        kinds: kinds.clone(),
        kind_deps: Arc::clone(&kind_deps),
    });
    let told = Arc::clone(&desk);
    let edits = ProviderEdits::new(ProviderEditsDeps {
        list: desk.clone(),
        store: Arc::new(StoredProviders::new(runtime(), desk.clone())),
        keyring: Arc::new(keyring),
        kinds,
        kind_deps,
        ids: Arc::new(CountedIds::new("new-")),
        recheck: Arc::new(move |id| locked(&told.rechecked).push(id.to_owned())),
    });
    (desk, Arc::new(edits))
}

fn fields_of(held: EntryAddFields) -> AddFields {
    AddFields {
        kind: held.kind,
        plan: held.plan,
        label: held.label,
        url: held.url,
        secret: held.secret,
    }
}

async fn outcome_of(
    edits: Arc<ProviderEdits>,
    edit: EntryEdit,
    cancel: CancelToken,
) -> EntryOutcome {
    let done = match edit {
        EntryEdit::Add(held) => edits
            .add(&fields_of(held.fields), &cancel)
            .await
            .map(|_| ()),
        EntryEdit::EditUrl(held) => edits.edit_url(&held.id, &held.url, &cancel).await,
        EntryEdit::EditKey(held) => edits.edit_key(&held.id, &held.key, &cancel).await,
        EntryEdit::ExtraUsage(held) => edits.extra_usage(&held.id, held.on).await,
        EntryEdit::Remove(held) => edits.remove(&held.id).await,
        EntryEdit::Reorder(held) => edits.reorder(&held.ids).await,
    };
    match done {
        Ok(()) => EntryOutcome::Saved,
        Err(EditError::Cancelled) => EntryOutcome::Cancelled,
        Err(EditError::Failed(_)) => EntryOutcome::Failed,
        Err(EditError::Refused(held)) => {
            EntryOutcome::parse(held.as_str()).expect("a refusal is an outcome")
        }
    }
}

pub fn edits(input: EntryEditsInput) -> Outcome<EntryEditsResult> {
    block_on(play(input))
}

/// The other edit's outcome, once it ends.
type Other = Arc<Mutex<Option<BoxFuture<'static, EntryOutcome>>>>;

async fn play(input: EntryEditsInput) -> EntryEditsResult {
    let (desk, edits) = desk_of(input.entries, &input.keys, input.states);
    let mut steps = Vec::new();
    for step in input.steps {
        let cancel = CancelToken::new();
        let other: Other = Arc::default();
        if step.fails.is_some() {
            locked(&desk.next).fails = step.fails;
        }
        if let Some(during) = step.during {
            let at_check = during.at == EntryEditsInputStepsItemDuringAt::Check;
            let (window, edits) = (Arc::clone(&desk), Arc::clone(&edits));
            let (cancel, other) = (cancel.clone(), Arc::clone(&other));
            let act: Act = Box::new(move || match during.event {
                EntryEditsInputStepsItemDuringEvent::Cancel(_) => {
                    cancel.cancel();
                    Box::pin(ready(()))
                }
                EntryEditsInputStepsItemDuringEvent::List(event) => {
                    *locked(&window.entries) = event.entries;
                    Box::pin(ready(()))
                }
                EntryEditsInputStepsItemDuringEvent::Edit(event) => {
                    let run = outcome_of(edits, event.edit, CancelToken::new());
                    begin(run, at_check, other)
                }
            });
            let mut next = locked(&desk.next);
            if at_check {
                next.check = Some(act);
            } else {
                next.key = Some(act);
            }
        }
        let outcome = outcome_of(Arc::clone(&edits), step.edit, cancel).await;
        let held = locked(&other).take();
        let other = match held {
            Some(run) => Some(run.await),
            None => None,
        };
        steps.push(EntryEditsResultStepsItem {
            outcome,
            other,
            log: std::mem::take(&mut *locked(&desk.log)),
        });
    }
    EntryEditsResult {
        steps,
        entries: locked(&desk.entries).clone(),
        keys: locked(&desk.keys)
            .iter()
            .map(|(id, text)| EntryEditsResultKeysItem {
                id: id.clone(),
                text: text.clone(),
            })
            .collect(),
        checks: locked(&desk.checks).clone(),
        rechecked: locked(&desk.rechecked).clone(),
    }
}

/// Runs the other edit to its end at a check; only starts it at a key store.
fn begin(
    run: impl Future<Output = EntryOutcome> + Send + 'static,
    at_check: bool,
    other: Other,
) -> BoxFuture<'static, ()> {
    let task = runtime().spawn(run);
    let mut ended: BoxFuture<'static, EntryOutcome> =
        Box::pin(async move { task.await.expect("the edit ends") });
    Box::pin(async move {
        if at_check {
            let outcome = ended.await;
            ended = Box::pin(ready(outcome));
        }
        *locked(&other) = Some(ended);
    })
}

pub fn add_line(input: EntryAddLineInput) -> Outcome<EntryAddLineResult> {
    block_on(add_lines(input))
}

async fn add_lines(input: EntryAddLineInput) -> EntryAddLineResult {
    let (desk, edits) = desk_of(Vec::new(), &Record::new(), input.states);
    let shown: Arc<Mutex<Vec<Option<KeyState>>>> = Arc::default();
    let line = Arc::new_cyclic(|line: &Weak<AddLine>| {
        let (line, shown) = (line.clone(), Arc::clone(&shown));
        let changed = move || {
            if let Some(line) = line.upgrade() {
                locked(&shown).push(line.state());
            }
        };
        AddLine::new(edits, Box::new(changed))
    });
    for add in input.adds {
        let fields = fields_of(add.fields);
        if add.fails.is_some() {
            locked(&desk.next).fails = add.fails;
        }
        if let Some(during) = add.during {
            let (line, fields) = (Arc::clone(&line), fields.clone());
            locked(&desk.next).check = Some(Box::new(move || {
                Box::pin(async move {
                    match during {
                        EntryAddLineInputAddsItemDuring::Add => line.add(&fields).await,
                        EntryAddLineInputAddsItemDuring::Dispose => line.dispose(),
                    }
                })
            }));
        }
        line.add(&fields).await;
    }
    EntryAddLineResult {
        shown: std::mem::take(&mut *locked(&shown)),
        added: line.added(),
        entries: locked(&desk.entries).clone(),
    }
}
