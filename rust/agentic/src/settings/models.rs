//! What the settings show of the models.

use nyaaai_contract::json::Record;
use nyaaai_contract::shapes::model::{
    BrowseModel, ModelRowCache, ModelUse, ModelView, ModelViewCache, ModelViewPrice,
    ModelViewStatus, RowIdentity, StoredRegistry, TestRecordCache, TestRecordChecks,
    TestRecordChecksReasoning, TestRecordChecksRecovery, TestRecordChecksSchema,
    TestRecordChecksToolPlus, Via,
};
use nyaaai_contract::shapes::provider::KeyReach;
use nyaaai_contract::shapes::settings::{
    RecordViewCache, RecordViewChecks, RecordViewChecksReasoning, RecordViewChecksRecovery,
    RecordViewChecksSchema, RecordViewChecksToolPlus, TableRowCache, TableRowStatus,
    TestVerdictFailed, TestVerdictFailedGate, TestVerdictPassed,
};
use nyaaai_contract::shapes::step::Effort;

pub use nyaaai_contract::shapes::settings::{
    ModelOption, ModelPick, RecordView, TableGroup, TableRow, TestVerdict,
};

use crate::models::registry::{
    Gate, RegistrySettings, failed_gate, model_list, registry_for, registry_of, select,
};
use crate::models::row_key::{parse_row_key_text, shown_id};
use crate::models::view::run_effort;
use crate::provider::resolver::ResolvedOption;
use crate::usage::text::{tokens_text, usd};

use super::text::{RefusalCode, status_text};

/// A dot between parts.
const DOT: &str = " \u{b7} ";

/// A use's pick as a host stores it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPick {
    pub key: String,
    pub effort: Option<Effort>,
}

/// A served row: its option with the entry that serves it.
#[derive(Debug, Clone, PartialEq)]
pub struct Served {
    pub key: String,
    pub view: ModelView,
    pub via: Via,
}

/// A listed entry's id and label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryLabel<'a> {
    pub id: &'a str,
    pub label: &'a str,
}

fn catalog_cache(cache: Option<ModelViewCache>) -> Option<TableRowCache> {
    cache.map(|held| match held {
        ModelViewCache::Implicit => TableRowCache::Implicit,
        ModelViewCache::Explicit => TableRowCache::Explicit,
    })
}

fn table_cache(cache: TestRecordCache) -> TableRowCache {
    match cache {
        TestRecordCache::Implicit => TableRowCache::Implicit,
        TestRecordCache::Explicit => TableRowCache::Explicit,
        TestRecordCache::None => TableRowCache::None,
    }
}

fn row_cache(cache: ModelRowCache) -> TableRowCache {
    match cache {
        ModelRowCache::Implicit => TableRowCache::Implicit,
        ModelRowCache::Explicit => TableRowCache::Explicit,
    }
}

fn table_status(status: ModelViewStatus) -> TableRowStatus {
    match status {
        ModelViewStatus::Ok => TableRowStatus::Ok,
        ModelViewStatus::Retired => TableRowStatus::Retired,
        ModelViewStatus::NoZdrHost => TableRowStatus::NoZdrHost,
        ModelViewStatus::NoTools => TableRowStatus::NoTools,
        ModelViewStatus::Unknown => TableRowStatus::Unknown,
    }
}

fn verdict_gate(gate: Gate) -> TestVerdictFailedGate {
    match gate {
        Gate::ToolPlus => TestVerdictFailedGate::ToolPlus,
        Gate::Recovery => TestVerdictFailedGate::Recovery,
        Gate::Reasoning => TestVerdictFailedGate::Reasoning,
    }
}

fn record_view_checks(checks: &TestRecordChecks) -> RecordViewChecks {
    RecordViewChecks {
        tool_plus: match checks.tool_plus {
            TestRecordChecksToolPlus::Pass => RecordViewChecksToolPlus::Pass,
            TestRecordChecksToolPlus::Fail => RecordViewChecksToolPlus::Fail,
            TestRecordChecksToolPlus::NA => RecordViewChecksToolPlus::NA,
        },
        recovery: match checks.recovery {
            TestRecordChecksRecovery::Pass => RecordViewChecksRecovery::Pass,
            TestRecordChecksRecovery::Fail => RecordViewChecksRecovery::Fail,
            TestRecordChecksRecovery::NA => RecordViewChecksRecovery::NA,
        },
        reasoning: match checks.reasoning {
            TestRecordChecksReasoning::Pass => RecordViewChecksReasoning::Pass,
            TestRecordChecksReasoning::Fail => RecordViewChecksReasoning::Fail,
            TestRecordChecksReasoning::NA => RecordViewChecksReasoning::NA,
        },
        schema: match checks.schema {
            TestRecordChecksSchema::Pass => RecordViewChecksSchema::Pass,
            TestRecordChecksSchema::Fail => RecordViewChecksSchema::Fail,
            TestRecordChecksSchema::NA => RecordViewChecksSchema::NA,
        },
    }
}

fn record_view_cache(cache: TestRecordCache) -> RecordViewCache {
    match cache {
        TestRecordCache::Implicit => RecordViewCache::Implicit,
        TestRecordCache::Explicit => RecordViewCache::Explicit,
        TestRecordCache::None => RecordViewCache::None,
    }
}

/// The served rows a use's list keeps.
pub fn served_list(
    options: &[ResolvedOption],
    use_: &ModelUse,
    registry: &RegistrySettings,
) -> Vec<Served> {
    let views: Vec<ModelView> = options.iter().map(|option| option.view.clone()).collect();
    let kept: Vec<String> = model_list(&views, use_.clone(), registry)
        .into_iter()
        .map(|view| view.row.key.clone())
        .collect();
    options
        .iter()
        .filter_map(|option| {
            let via = option.via.clone()?;
            kept.contains(&option.key).then(|| Served {
                key: option.key.clone(),
                view: option.view.clone(),
                via,
            })
        })
        .collect()
}

/// A gone local pick never falls back.
pub fn pick_of(stored: &StoredPick, list: &[Served]) -> ModelPick {
    if matches!(parse_row_key_text(&stored.key), Some(RowIdentity::Local(_)))
        && !list.iter().any(|option| option.key == stored.key)
    {
        return ModelPick {
            picked: None,
            marked: true,
            effort: None,
        };
    }
    let views: Vec<ModelView> = list.iter().map(|option| option.view.clone()).collect();
    let selection = select(&stored.key, &views);
    let view = selection
        .id
        .as_ref()
        .and_then(|id| list.iter().find(|option| &option.key == id))
        .map(|option| &option.view);
    ModelPick {
        picked: selection.id,
        marked: selection.marked,
        effort: run_effort(view, stored.effort),
    }
}

/// A served row as a pick lists it.
pub fn model_option(served: &Served) -> ModelOption {
    let view = &served.view;
    let mut facts: Vec<String> = Vec::new();
    if let Some(ModelViewPrice::Price(price)) = &view.price {
        facts.push(format!(
            "{} / {}",
            usd(price.prompt.0),
            usd(price.completion.0)
        ));
    }
    if let Some(limit) = view.prompt_limit {
        facts.push(tokens_text(limit));
    }
    facts.push(served.via.label.clone());
    ModelOption {
        key: served.key.clone(),
        label: view.row.label.clone(),
        via: served.via.clone(),
        facts: facts.join(DOT),
        efforts: view.efforts.clone(),
    }
}

/// Curated and added rows: hosted first, then one group per local entry.
pub fn model_table(
    options: &[ResolvedOption],
    stored: &StoredRegistry,
    entries: &[EntryLabel<'_>],
) -> Vec<TableGroup> {
    let ids: Vec<&str> = entries.iter().map(|entry| entry.id).collect();
    let registry = registry_of(stored, &ids);
    let mut hosted = TableGroup {
        entry: None,
        label: "Hosted".to_owned(),
        rows: Vec::new(),
    };
    let mut local: Vec<TableGroup> = Vec::new();
    for option in options {
        let row = &option.view.row;
        let added_by = entries
            .iter()
            .find(|entry| {
                registry_for(stored, Some(entry.id))
                    .added
                    .contains(&row.key)
            })
            .map(|entry| entry.id);
        let curated = matches!(row.identity, RowIdentity::Curated(_));
        if !curated && added_by.is_none() {
            continue;
        }
        let made = table_row(option, &registry, added_by);
        let local_at = match &row.identity {
            RowIdentity::Local(held) => entries
                .iter()
                .find(|entry| entry.id == held.entry)
                .and_then(|entry| {
                    local
                        .iter()
                        .position(|group| group.entry.as_deref() == Some(entry.id))
                        .or_else(|| {
                            local.push(TableGroup {
                                entry: Some(entry.id.to_owned()),
                                label: entry.label.to_owned(),
                                rows: Vec::new(),
                            });
                            Some(local.len() - 1)
                        })
                }),
            _ => None,
        };
        match local_at {
            Some(at) => local[at].rows.push(made),
            None => hosted.rows.push(made),
        }
    }
    let mut groups = vec![hosted];
    groups.extend(local);
    groups
        .into_iter()
        .filter(|group| !group.rows.is_empty())
        .collect()
}

fn table_row(
    option: &ResolvedOption,
    registry: &RegistrySettings,
    added_by: Option<&str>,
) -> TableRow {
    let view = &option.view;
    let row = &view.row;
    let curated = matches!(row.identity, RowIdentity::Curated(_));
    let warning = status_text(view.status, view.data_kept.is_some());
    let named = registry
        .tested
        .iter()
        .find(|(key, _)| *key == row.key)
        .map(|(_, record)| table_cache(record.cache));
    let cache = if curated {
        catalog_cache(view.cache)
    } else {
        named
    }
    .unwrap_or_else(|| row_cache(row.cache));
    let (prompt, completion) = match &view.price {
        Some(ModelViewPrice::Price(price)) => (Some(price.prompt), Some(price.completion)),
        _ => (None, None),
    };
    TableRow {
        key: row.key.clone(),
        display: shown_id(&row.identity),
        label: row.label.clone(),
        via: option.via.clone(),
        added_by: added_by.map(str::to_owned),
        shown: !registry.hidden.contains(&row.family),
        status: table_status(view.status),
        warning: (!warning.is_empty()).then(|| warning.to_owned()),
        context: view.prompt_limit,
        prompt,
        completion,
        // A test needs tool hosts.
        tools: curated || view.status == ModelViewStatus::Ok,
        schema: row.schema,
        reasoning: row.reasoning,
        cache,
    }
}

pub fn test_verdict(checks: &TestRecordChecks) -> TestVerdict {
    match failed_gate(checks) {
        None => TestVerdict::Passed(TestVerdictPassed {}),
        Some(gate) => TestVerdict::Failed(TestVerdictFailed {
            gate: verdict_gate(gate),
        }),
    }
}

/// Records by listed entry, then row key.
pub fn record_views(stored: &StoredRegistry, entries: &[&str]) -> Record<Record<RecordView>> {
    let mut out = Record::new();
    for id in entries {
        let settings = registry_for(stored, Some(id));
        let mut views = Record::new();
        for (key, record) in &settings.tested {
            views.insert(
                key.as_str(),
                RecordView {
                    checks: record_view_checks(&record.checks),
                    cache: record_view_cache(record.cache),
                    cost: record.cost,
                    date: record.date.clone(),
                    verdict: test_verdict(&record.checks),
                    added: settings.added.contains(key),
                    estimated: record.estimated == Some(true),
                },
            );
        }
        out.insert(*id, views);
    }
    out
}

/// Why a listed model cannot be tested, judged before its key.
pub fn test_refusal(
    model: Option<&BrowseModel>,
    registry: &RegistrySettings,
) -> Option<RefusalCode> {
    let Some(model) = model else {
        return Some(RefusalCode::Untestable);
    };
    let verdict = registry
        .tested
        .iter()
        .find(|(key, _)| *key == model.id)
        .map(|(_, record)| test_verdict(&record.checks));
    super::browser::test_block(model, verdict.as_ref())
}

/// Why a key cannot pay for a test.
pub fn reach_refusal(reach: KeyReach) -> Option<RefusalCode> {
    match reach {
        KeyReach::Ok => None,
        KeyReach::Unreachable => Some(RefusalCode::Unreachable),
        _ => Some(RefusalCode::NoKey),
    }
}
