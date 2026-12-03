//! The shared settings screen's data in one value.

use nyaaai_contract::shapes::model::{ModelUse, StoredRegistry};
use nyaaai_contract::shapes::provider::{KindLine, ProviderView};
use nyaaai_contract::shapes::settings::{ModelsView, SettingsSnapshot, TestView, UseView};

use crate::models::registry::registry_of;
use crate::provider::resolver::ResolvedOption;

use super::models::{
    EntryLabel, StoredPick, model_option, model_table, pick_of, record_views, served_list,
};

/// One use's rows and its stored pick.
#[derive(Debug, Clone, PartialEq)]
pub struct UseChoices {
    pub use_: ModelUse,
    /// The resolver's `rows(use)`.
    pub options: Vec<ResolvedOption>,
    pub stored: StoredPick,
}

/// What a host gives the screen beside its own fields.
pub struct SnapshotParts<'a> {
    pub providers: Vec<ProviderView>,
    pub kinds: Vec<KindLine>,
    pub zdr_only: bool,
    pub test: Option<TestView>,
    pub entries: &'a [EntryLabel<'a>],
    pub stored: StoredRegistry,
    /// In screen order; null until the rows load.
    pub uses: Option<Vec<UseChoices>>,
}

/// The table shows the rows of the first use that hides families.
fn models_view(uses: &[UseChoices], parts: &SnapshotParts<'_>) -> ModelsView {
    let ids: Vec<&str> = parts.entries.iter().map(|entry| entry.id).collect();
    let merged = registry_of(&parts.stored, &ids);
    let shown = uses
        .iter()
        .find(|each| each.use_.hides)
        .or_else(|| uses.first());
    ModelsView {
        uses: uses
            .iter()
            .map(|each| {
                let list = served_list(&each.options, &each.use_, &merged);
                UseView {
                    use_: each.use_.name.clone(),
                    options: list.iter().map(model_option).collect(),
                    pick: pick_of(&each.stored, &list),
                }
            })
            .collect(),
        table: shown.map_or_else(Vec::new, |each| {
            model_table(&each.options, &parts.stored, parts.entries)
        }),
    }
}

pub fn settings_snapshot(parts: SnapshotParts<'_>) -> SettingsSnapshot {
    let ids: Vec<&str> = parts.entries.iter().map(|entry| entry.id).collect();
    let models = parts.uses.as_ref().map(|uses| models_view(uses, &parts));
    let records = record_views(&parts.stored, &ids);
    SettingsSnapshot {
        providers: parts.providers,
        kinds: parts.kinds,
        models,
        records,
        zdr_only: parts.zdr_only,
        test: parts.test,
    }
}
