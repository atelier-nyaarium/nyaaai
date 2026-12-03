//! Model settings cases.

use nyaaai_agentic::models::registry::{
    RawRegistry, parse_registry, registry_for, registry_of, registry_rows,
};
use nyaaai_agentic::models::view::unknown_view;
use nyaaai_agentic::provider::resolver::ResolvedOption;
use nyaaai_agentic::settings::model_edits::{self as edits, ModelChange, RecordPlan};
use nyaaai_agentic::settings::models::{
    self as models, EntryLabel, StoredPick, TableGroup, TableRow, TestVerdict,
};
use nyaaai_agentic::settings::text::{self, RefusalAbout, RefusalCode};
use nyaaai_contract::json::Record;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::model::{
    BrowseModel, BrowseModelPrice, BrowseModelTools, ModelViewPrice, ModelViewStatus,
    StoredRegistry, TestRecord, TestRecordCache, TestRecordChecks, TestRecordChecksReasoning,
    TestRecordChecksRecovery, TestRecordChecksSchema, TestRecordChecksToolPlus,
    TestRecordVerifiedPrice,
};
use nyaaai_contract::shapes::provider::{KindLineField, ProviderKindName};
use nyaaai_contract::shapes::settings::{TableRowStatus, TestVerdictFailedGate};
use nyaaai_testkit::cases::Outcome;

use super::super::shapes::*;

/// One generated shape as another with the same wire form.
fn convert<From: Shape, To: Shape>(held: &From) -> Outcome<To> {
    To::decode(&held.encode()).map_err(|refused| refused.to_string())
}

pub(super) fn ids_of(entries: &[SettingsEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.id.as_str()).collect()
}

fn listed(entries: &[SettingsEntry]) -> Vec<(&str, ProviderKindName)> {
    entries
        .iter()
        .map(|entry| (entry.id.as_str(), entry.kind))
        .collect()
}

pub(super) fn stored_of(raw: &SettingsRaw, ids: &[&str]) -> StoredRegistry {
    let value = raw.encode();
    parse_registry(
        RawRegistry {
            records: value.get("records"),
            added: value.get("added"),
            hidden: value.get("hidden"),
        },
        ids,
    )
}

pub(super) fn options_of(
    raw: &SettingsRaw,
    entries: &[SettingsEntry],
    seen: &[SettingsSeen],
) -> Outcome<Vec<ResolvedOption>> {
    let ids = ids_of(entries);
    let stored = stored_of(raw, &ids);
    let rows = registry_rows(&stored, &listed(entries));
    let mut views = Vec::new();
    for item in seen {
        let row = rows
            .iter()
            .find(|row| row.key == item.key)
            .ok_or_else(|| format!("No row {}.", item.key))?;
        let mut view = unknown_view(row);
        view.efforts = item.efforts.clone().unwrap_or_default();
        view.status = convert::<_, ModelViewStatus>(&item.status)?;
        view.price = item
            .price
            .as_ref()
            .map(convert::<_, ModelViewPrice>)
            .transpose()?;
        view.prompt_limit = item.prompt_limit;
        view.data_kept = item.data_kept;
        view.cache = item
            .cache
            .as_ref()
            .map(convert::<_, nyaaai_contract::shapes::model::ModelViewCache>)
            .transpose()?;
        views.push(view);
    }
    Ok(seen
        .iter()
        .zip(views)
        .map(|(item, view)| ResolvedOption {
            key: item.key.clone(),
            view,
            via: item.via.clone(),
        })
        .collect())
}

fn refusal_result(code: RefusalCode) -> Outcome<SettingsRefusal> {
    SettingsRefusal::parse(code.as_str()).ok_or_else(|| format!("No refusal {}.", code.as_str()))
}

fn code_of(code: SettingsRefusal) -> Outcome<RefusalCode> {
    RefusalCode::parse(code.as_str()).ok_or_else(|| format!("No refusal {}.", code.as_str()))
}

fn status_result(status: TableRowStatus) -> Outcome<SettingsStatus> {
    SettingsStatus::parse(status.as_str()).ok_or_else(|| format!("No status {}.", status.as_str()))
}

fn view_status(status: SettingsStatus) -> Outcome<ModelViewStatus> {
    ModelViewStatus::parse(status.as_str()).ok_or_else(|| format!("No status {}.", status.as_str()))
}

fn gate_result(gate: TestVerdictFailedGate) -> Outcome<SettingsGate> {
    SettingsGate::parse(gate.as_str()).ok_or_else(|| format!("No gate {}.", gate.as_str()))
}

/// One use's list, and each stored pick over it.
pub fn model_picks(input: RegistryModelPicksInput) -> Outcome<RegistryModelPicksResult> {
    let ids = ids_of(&input.entries);
    let stored = stored_of(&input.raw, &ids);
    let registry = registry_of(&stored, &ids);
    let options = options_of(&input.raw, &input.entries, &input.seen)?;
    let list = models::served_list(&options, &input.use_, &registry);
    Ok(RegistryModelPicksResult {
        options: list
            .iter()
            .map(|served| {
                let option = models::model_option(served);
                RegistryModelPicksResultOptionsItem {
                    key: option.key,
                    label: option.label,
                    via: option.via,
                    facts: option.facts,
                    efforts: option.efforts,
                }
            })
            .collect(),
        picks: input
            .picks
            .iter()
            .map(|stored_pick| {
                let pick = models::pick_of(
                    &StoredPick {
                        key: stored_pick.key.clone(),
                        effort: stored_pick.effort,
                    },
                    &list,
                );
                RegistryModelPicksResultPicksItem {
                    picked: pick.picked,
                    marked: pick.marked,
                    effort: pick.effort,
                }
            })
            .collect(),
    })
}

fn verdict_result(
    verdict: &TestVerdict,
) -> Outcome<RegistryModelTableResultRecordsValueValueVerdict> {
    Ok(match verdict {
        TestVerdict::Passed(_) => RegistryModelTableResultRecordsValueValueVerdict::Passed(
            RegistryModelTableResultRecordsValueValueVerdictPassed {},
        ),
        TestVerdict::Failed(held) => RegistryModelTableResultRecordsValueValueVerdict::Failed(
            RegistryModelTableResultRecordsValueValueVerdictFailed {
                gate: gate_result(held.gate)?,
            },
        ),
    })
}

fn row_result(row: TableRow) -> Outcome<SettingsRow> {
    Ok(SettingsRow {
        key: row.key,
        display: row.display,
        label: row.label,
        via: row.via,
        added_by: row.added_by,
        shown: row.shown,
        status: status_result(row.status)?,
        warning: row.warning,
        context: row.context,
        prompt: row.prompt,
        completion: row.completion,
        tools: row.tools,
        schema: row.schema,
        reasoning: row.reasoning,
        cache: convert::<_, SettingsCache>(&row.cache)?,
    })
}

fn group_result(group: TableGroup) -> Outcome<RegistryModelTableResultGroupsItem> {
    Ok(RegistryModelTableResultGroupsItem {
        entry: group.entry,
        label: group.label,
        rows: group
            .rows
            .into_iter()
            .map(row_result)
            .collect::<Outcome<Vec<_>>>()?,
    })
}

fn records_result(
    views: &Record<Record<models::RecordView>>,
) -> Outcome<Record<Record<RegistryModelTableResultRecordsValueValue>>> {
    let mut out = Record::new();
    for (entry, held) in views.iter() {
        let mut inner = Record::new();
        for (key, view) in held.iter() {
            inner.insert(
                key,
                RegistryModelTableResultRecordsValueValue {
                    verdict: verdict_result(&view.verdict)?,
                    added: view.added,
                    checks: convert::<_, RegistryModelTableResultRecordsValueValueChecks>(
                        &view.checks,
                    )?,
                    cache: convert::<_, SettingsCache>(&view.cache)?,
                    cost: view.cost,
                    estimated: view.estimated,
                    date: view.date.clone(),
                },
            );
        }
        out.insert(entry, inner);
    }
    Ok(out)
}

pub fn model_table(input: RegistryModelTableInput) -> Outcome<RegistryModelTableResult> {
    let ids = ids_of(&input.entries);
    let stored = stored_of(&input.raw, &ids);
    let options = options_of(&input.raw, &input.entries, &input.seen)?;
    let labels: Vec<EntryLabel> = input
        .entries
        .iter()
        .map(|entry| EntryLabel {
            id: &entry.id,
            label: &entry.label,
        })
        .collect();
    let groups = models::model_table(&options, &stored, &labels);
    let views = models::record_views(&stored, &ids);
    Ok(RegistryModelTableResult {
        groups: groups
            .into_iter()
            .map(group_result)
            .collect::<Outcome<Vec<_>>>()?,
        records: records_result(&views)?,
    })
}

fn record_of(held: &SettingsEditRecord) -> TestRecord {
    TestRecord {
        label: held.label.clone(),
        date: "2026-01-01".to_owned(),
        cost: 0.01,
        estimated: None,
        checks: TestRecordChecks {
            tool_plus: match held.tool_plus {
                SettingsEditRecordToolPlus::Pass => TestRecordChecksToolPlus::Pass,
                SettingsEditRecordToolPlus::Fail => TestRecordChecksToolPlus::Fail,
            },
            recovery: TestRecordChecksRecovery::Pass,
            reasoning: TestRecordChecksReasoning::NA,
            schema: TestRecordChecksSchema::Pass,
        },
        reasoning: false,
        cache: TestRecordCache::None,
        verified_price: TestRecordVerifiedPrice {
            prompt: 1.0,
            completion: 2.0,
        },
    }
}

enum Planned {
    Change(ModelChange),
    Plan {
        entry: String,
        key: String,
        plan: RecordPlan,
    },
}

/// Each edit runs over what the edits before it stored.
pub fn model_edits(input: RegistryModelEditsInput) -> Outcome<RegistryModelEditsResult> {
    let mut raw = input.raw;
    let mut pick = StoredPick {
        key: input.pick.key.clone(),
        effort: input.pick.effort,
    };
    let mut zdr_only = input.zdr_only;
    let ids = ids_of(&input.entries);
    let listed = listed(&input.entries);
    let mut steps = Vec::new();
    for edit in &input.edits {
        let stored = stored_of(&raw, &ids);
        let planned = match edit {
            SettingsEdit::Pick(held) => {
                let options = options_of(&raw, &input.entries, &input.seen)?;
                let list = models::served_list(&options, &input.use_, &registry_of(&stored, &ids));
                edits::edit_pick(&pick, &input.use_.name, &list, &held.key).map(Planned::Change)
            }
            SettingsEdit::Effort(held) => {
                let options = options_of(&raw, &input.entries, &input.seen)?;
                let list = models::served_list(&options, &input.use_, &registry_of(&stored, &ids));
                edits::edit_effort(&pick, &input.use_.name, &list, &held.effort)
                    .map(Planned::Change)
            }
            SettingsEdit::Shown(held) => {
                edits::edit_shown(&stored, &listed, &held.key, held.shown).map(Planned::Change)
            }
            SettingsEdit::Add(held) => {
                edits::add_model(&stored, &listed, &held.entry, &held.key).map(Planned::Change)
            }
            SettingsEdit::Remove(held) => {
                edits::remove_model(&stored, &listed, &held.entry, &held.key).map(Planned::Change)
            }
            SettingsEdit::ZdrOnly(held) => {
                Ok(Planned::Change(edits::edit_zdr_only(zdr_only, held.on)))
            }
            SettingsEdit::Record(held) => {
                edits::plan_record(&stored, &listed, &held.entry, &held.key, record_of(held)).map(
                    |plan| Planned::Plan {
                        entry: held.entry.clone(),
                        key: held.key.clone(),
                        plan,
                    },
                )
            }
        };
        let (change, record) = match planned {
            Err(refusal) => {
                steps.push(RegistryModelEditsResultStepsItem {
                    refused: Some(refusal_result(refusal)?),
                    change: None,
                });
                continue;
            }
            Ok(Planned::Change(change)) => (change, None),
            Ok(Planned::Plan { entry, key, plan }) => {
                let record = plan.record;
                let mut held = raw.records.get(&entry).cloned().unwrap_or_default();
                held.insert(key, record.encode());
                raw.records.insert(entry, held);
                (
                    ModelChange {
                        added: plan.added,
                        ..ModelChange::default()
                    },
                    Some(record),
                )
            }
        };
        if let Some(added) = &change.added {
            raw.added = added.clone();
        }
        if let Some(hidden) = &change.hidden {
            raw.hidden = hidden.clone();
        }
        if let Some(pick_change) = &change.pick {
            pick.key = pick_change.key.clone();
        }
        if let Some(effort_change) = &change.effort {
            pick.effort = Some(effort_change.effort);
        }
        if let Some(on) = change.zdr_only {
            zdr_only = on;
        }
        steps.push(RegistryModelEditsResultStepsItem {
            refused: None,
            change: Some(SettingsChange {
                pick: change.pick.map(|held| SettingsChangePick {
                    use_: held.use_,
                    key: held.key,
                }),
                effort: change.effort.map(|held| SettingsChangeEffort {
                    use_: held.use_,
                    effort: held.effort,
                }),
                added: change.added,
                hidden: change.hidden,
                zdr_only: change.zdr_only,
                record,
            }),
        });
    }
    Ok(RegistryModelEditsResult { steps })
}

/// A model as its browser lists it.
fn browsed(held: &RegistryTestRefusalsInputModelsItem) -> BrowseModel {
    BrowseModel {
        id: held.id.clone(),
        display: held.id.clone(),
        label: held.id.clone(),
        curated: held.curated,
        description: String::new(),
        context: None,
        inputs: Vec::new(),
        outputs: Vec::new(),
        parameters: Vec::new(),
        price: BrowseModelPrice::Unknown,
        tools: match held.tools {
            RegistryTestRefusalsInputModelsItemTools::Ok => BrowseModelTools::Ok,
            RegistryTestRefusalsInputModelsItemTools::None => BrowseModelTools::None,
            RegistryTestRefusalsInputModelsItemTools::NoZdrHost => BrowseModelTools::NoZdrHost,
        },
        retestable: held.retestable,
        family: None,
    }
}

/// Null: a test may start.
pub fn test_refusals(input: RegistryTestRefusalsInput) -> Outcome<RegistryTestRefusalsResult> {
    let ids = [input.entry.as_str()];
    let stored = stored_of(&input.raw, &ids);
    let registry = registry_for(&stored, Some(&input.entry));
    let mut models = Vec::new();
    for item in &input.models {
        let model = item.as_ref().map(browsed);
        let refusal = models::test_refusal(model.as_ref(), &registry);
        models.push(match refusal {
            None => None,
            Some(code) => Some(refusal_result(code)?),
        });
    }
    let mut reaches = Vec::new();
    for reach in &input.reaches {
        reaches.push(match models::reach_refusal(*reach) {
            None => None,
            Some(code) => Some(refusal_result(code)?),
        });
    }
    Ok(RegistryTestRefusalsResult { models, reaches })
}

pub fn settings_text(input: RegistrySettingsTextInput) -> Outcome<RegistrySettingsTextResult> {
    let mut refusals = Vec::new();
    for item in &input.refusals {
        let about = RefusalAbout {
            provider: item.about.provider.clone(),
            field: item.about.field.map(|field| match field {
                RegistrySettingsTextInputRefusalsItemAboutField::Key => KindLineField::Key,
                RegistrySettingsTextInputRefusalsItemAboutField::Url => KindLineField::Url,
            }),
            list: item.about.list.clone(),
        };
        refusals.push(text::refusal_text(code_of(item.code)?, &about));
    }
    let mut views = Vec::new();
    for view in &input.views {
        let status = view_status(view.status)?;
        views.push(text::status_text(status, view.data_kept.is_some()).to_owned());
    }
    Ok(RegistrySettingsTextResult { refusals, views })
}
