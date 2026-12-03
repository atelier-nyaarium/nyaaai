//! Model edits: what is stored in, what changes out.

use nyaaai_contract::json::Record;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::model::{RowIdentity, StoredRegistry, TestRecord};
use nyaaai_contract::shapes::provider::ProviderKindName;
use nyaaai_contract::shapes::step::Effort;

use crate::models::registry::{
    curated_under, offered, parse_test_record, passed, registry_for, registry_of, registry_rows,
    select, tested_under,
};
use crate::models::row_key::parse_row_key_text;

use super::models::{Served, StoredPick};
use super::text::RefusalCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickChange {
    pub use_: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffortChange {
    pub use_: String,
    pub effort: Effort,
}

/// Each field is the whole new value; none: nothing to write.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelChange {
    pub pick: Option<PickChange>,
    pub effort: Option<EffortChange>,
    /// Keys by entry.
    pub added: Option<Record<Vec<String>>>,
    /// Families and keys.
    pub hidden: Option<Vec<String>>,
    pub zdr_only: Option<bool>,
}

/// A record for its entry and key, and the added models if it passed.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordPlan {
    pub record: TestRecord,
    pub added: Option<Record<Vec<String>>>,
}

/// An entry that adds none is left out.
fn with_added(stored: &StoredRegistry, entry: &str, keys: Vec<String>) -> Record<Vec<String>> {
    let mut added = stored.added.clone();
    added.insert(entry, keys);
    let mut out = Record::new();
    for (key, held) in added.iter() {
        if !held.is_empty() {
            out.insert(key, held.clone());
        }
    }
    out
}

/// Keeps the effort: a pick resolves it.
pub fn edit_pick(
    stored: &StoredPick,
    use_: &str,
    list: &[Served],
    key: &str,
) -> Result<ModelChange, RefusalCode> {
    if !list.iter().any(|option| option.key == key) {
        return Err(RefusalCode::NotOffered);
    }
    if stored.key == key {
        return Ok(ModelChange::default());
    }
    Ok(ModelChange {
        pick: Some(PickChange {
            use_: use_.to_owned(),
            key: key.to_owned(),
        }),
        ..ModelChange::default()
    })
}

/// Judged by the stored pick over the list.
pub fn edit_effort(
    stored: &StoredPick,
    use_: &str,
    list: &[Served],
    typed: &str,
) -> Result<ModelChange, RefusalCode> {
    let views: Vec<_> = list.iter().map(|option| option.view.clone()).collect();
    let picked = select(&stored.key, &views).id;
    let efforts = picked
        .as_ref()
        .and_then(|id| list.iter().find(|option| &option.key == id))
        .map_or_else(Vec::new, |option| option.view.efforts.clone());
    let Some(effort) = Effort::parse(typed).filter(|effort| efforts.contains(effort)) else {
        return Err(RefusalCode::NoEffort);
    };
    if stored.effort == Some(effort) {
        return Ok(ModelChange::default());
    }
    Ok(ModelChange {
        effort: Some(EffortChange {
            use_: use_.to_owned(),
            effort,
        }),
        ..ModelChange::default()
    })
}

/// Hides or shows the row's family; an added model is its own.
pub fn edit_shown(
    stored: &StoredRegistry,
    entries: &[(&str, ProviderKindName)],
    key: &str,
    shown: bool,
) -> Result<ModelChange, RefusalCode> {
    let ids: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
    let rows = registry_rows(stored, entries);
    let Some(row) = rows.iter().find(|row| row.key == key) else {
        return Err(RefusalCode::NotInTable);
    };
    if !offered(row, &registry_of(stored, &ids)) {
        return Err(RefusalCode::NotInTable);
    }
    let family = &row.family;
    if stored.hidden.contains(family) != shown {
        return Ok(ModelChange::default());
    }
    let hidden = if shown {
        stored
            .hidden
            .iter()
            .filter(|each| *each != family)
            .cloned()
            .collect()
    } else {
        let mut next = stored.hidden.clone();
        next.push(family.clone());
        next
    };
    Ok(ModelChange {
        hidden: Some(hidden),
        ..ModelChange::default()
    })
}

/// Adds a passed model again, with no test.
pub fn add_model(
    stored: &StoredRegistry,
    entries: &[(&str, ProviderKindName)],
    entry: &str,
    key: &str,
) -> Result<ModelChange, RefusalCode> {
    if !entries.iter().any(|(id, _)| *id == entry) {
        return Err(RefusalCode::NotPassed);
    }
    let settings = registry_for(stored, Some(entry));
    let Some(record) = settings
        .tested
        .iter()
        .find(|(held, _)| held == key)
        .map(|(_, record)| record)
    else {
        return Err(RefusalCode::NotPassed);
    };
    if !passed(record) {
        return Err(RefusalCode::NotPassed);
    }
    if settings.added.iter().any(|each| each == key) {
        return Ok(ModelChange::default());
    }
    let mut keys = settings.added.clone();
    keys.push(key.to_owned());
    Ok(ModelChange {
        added: Some(with_added(stored, entry, keys)),
        ..ModelChange::default()
    })
}

/// A key no entry adds is hidden no more.
pub fn remove_model(
    stored: &StoredRegistry,
    entries: &[(&str, ProviderKindName)],
    entry: &str,
    key: &str,
) -> Result<ModelChange, RefusalCode> {
    let keys = if entries.iter().any(|(id, _)| *id == entry) {
        registry_for(stored, Some(entry)).added
    } else {
        Vec::new()
    };
    if !keys.iter().any(|each| each == key) {
        return Err(RefusalCode::NotAdded);
    }
    let left: Vec<String> = keys.iter().filter(|each| *each != key).cloned().collect();
    let added = with_added(stored, entry, left);
    let elsewhere = added.values().any(|each| each.contains(&key.to_owned()));
    if elsewhere || !stored.hidden.iter().any(|each| each == key) {
        return Ok(ModelChange {
            added: Some(added),
            ..ModelChange::default()
        });
    }
    let hidden = stored
        .hidden
        .iter()
        .filter(|each| *each != key)
        .cloned()
        .collect();
    Ok(ModelChange {
        added: Some(added),
        hidden: Some(hidden),
        ..ModelChange::default()
    })
}

pub fn edit_zdr_only(stored: bool, on: bool) -> ModelChange {
    if stored == on {
        return ModelChange::default();
    }
    ModelChange {
        zdr_only: Some(on),
        ..ModelChange::default()
    }
}

/// What a host's `ModelRegistry.record` writes, beside the records it cannot read.
pub fn plan_record(
    stored: &StoredRegistry,
    entries: &[(&str, ProviderKindName)],
    entry: &str,
    key: &str,
    record: TestRecord,
) -> Result<RecordPlan, RefusalCode> {
    let listed = entries
        .iter()
        .find(|(id, _)| *id == entry)
        .map(|(_, kind)| *kind);
    let identity = parse_row_key_text(key);
    let misbound = matches!(&identity, Some(RowIdentity::Hosted(held))
        if listed.is_some_and(|kind| held.provider != kind || curated_under(kind, &held.id)));
    if !tested_under(key, entry) || misbound {
        return Err(RefusalCode::NotRecordable);
    }
    if listed.is_none() {
        return Err(RefusalCode::Missing);
    }
    let Some(parsed) = parse_test_record(&record.encode()) else {
        return Err(RefusalCode::BadRecord);
    };
    let settings = registry_for(stored, Some(entry));
    if !passed(&parsed) || settings.added.iter().any(|each| each == key) {
        return Ok(RecordPlan {
            record: parsed,
            added: None,
        });
    }
    let mut keys = settings.added.clone();
    keys.push(key.to_owned());
    Ok(RecordPlan {
        record: parsed,
        added: Some(with_added(stored, entry, keys)),
    })
}
