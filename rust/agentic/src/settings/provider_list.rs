//! Changes to the stored provider list, each from one list to the next.

use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::provider::{ProviderEntry, ProviderKindName, ProviderPlan};
use nyaaai_contract::shapes::settings::RefusalCode;

use crate::provider::entry::parse_entry;

/// Why an edit saved nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Invalid,
    Rejected,
    Unreachable,
    Insecure,
    Changed,
    Missing,
}

impl Refusal {
    /// The code, as TypeScript has it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::Rejected => "rejected",
            Self::Unreachable => "unreachable",
            Self::Insecure => "insecure",
            Self::Changed => "changed",
            Self::Missing => "missing",
        }
    }
}

impl From<Refusal> for RefusalCode {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Invalid => Self::Invalid,
            Refusal::Rejected => Self::Rejected,
            Refusal::Unreachable => Self::Unreachable,
            Refusal::Insecure => Self::Insecure,
            Refusal::Changed => Self::Changed,
            Refusal::Missing => Self::Missing,
        }
    }
}

/// The next list, or why there is none.
pub type Planned = Result<Vec<ProviderEntry>, Refusal>;

/// `kind` and `plan` are what the entry must still have.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryPatch {
    pub kind: Option<ProviderKindName>,
    pub plan: Option<ProviderPlan>,
    pub label: Option<String>,
    pub url: Option<String>,
}

fn held<'a>(stored: &'a [ProviderEntry], id: &str) -> Result<&'a ProviderEntry, Refusal> {
    stored
        .iter()
        .find(|entry| entry.id == id)
        .ok_or(Refusal::Missing)
}

fn replaced(stored: &[ProviderEntry], next: &ProviderEntry) -> Planned {
    let next = parse_entry(&next.encode()).ok_or(Refusal::Invalid)?;
    Ok(stored
        .iter()
        .map(|entry| if entry.id == next.id { &next } else { entry })
        .cloned()
        .collect())
}

/// A listed id is refused.
pub fn add_entry(stored: &[ProviderEntry], entry: &ProviderEntry) -> Planned {
    let next = parse_entry(&entry.encode()).ok_or(Refusal::Invalid)?;
    if held(stored, &next.id).is_ok() {
        return Err(Refusal::Invalid);
    }
    Ok(stored.iter().cloned().chain([next]).collect())
}

pub fn edit_entry(stored: &[ProviderEntry], id: &str, patch: &EntryPatch) -> Planned {
    let mut next = held(stored, id)?.clone();
    if patch.kind.is_some_and(|kind| kind != next.kind)
        || (patch.plan.is_some() && patch.plan != next.plan)
    {
        return Err(Refusal::Changed);
    }
    if let Some(label) = &patch.label {
        next.label.clone_from(label);
    }
    if patch.url.is_some() {
        next.url.clone_from(&patch.url);
    }
    replaced(stored, &next)
}

/// A plan without it keeps none.
pub fn set_extra_usage(stored: &[ProviderEntry], id: &str, on: bool) -> Planned {
    let next = ProviderEntry {
        extra_usage: Some(on),
        ..held(stored, id)?.clone()
    };
    replaced(stored, &next)
}

pub fn remove_entry(stored: &[ProviderEntry], id: &str) -> Vec<ProviderEntry> {
    stored
        .iter()
        .filter(|entry| entry.id != id)
        .cloned()
        .collect()
}

/// Named entries first, in that order; the rest keep theirs.
pub fn reorder_entries(stored: &[ProviderEntry], ids: &[String]) -> Vec<ProviderEntry> {
    let mut next = stored.to_vec();
    next.sort_by_key(|entry| {
        ids.iter()
            .position(|id| *id == entry.id)
            .unwrap_or(ids.len())
    });
    next
}
