//! Settings snapshot cases.

use nyaaai_agentic::settings::models::{EntryLabel, StoredPick};
use nyaaai_agentic::settings::snapshot::{
    SnapshotParts, UseChoices, settings_snapshot as build_snapshot,
};
use nyaaai_testkit::cases::Outcome;

use super::super::shapes::*;
use super::settings::{ids_of, options_of, stored_of};

pub fn settings_snapshot(
    input: RegistrySettingsSnapshotInput,
) -> Outcome<RegistrySettingsSnapshotResult> {
    let ids = ids_of(&input.entries);
    let stored = stored_of(&input.raw, &ids);
    let labels: Vec<EntryLabel> = input
        .entries
        .iter()
        .map(|entry| EntryLabel {
            id: &entry.id,
            label: &entry.label,
        })
        .collect();
    let uses = match &input.uses {
        None => None,
        Some(items) => {
            let mut built = Vec::new();
            for item in items {
                built.push(UseChoices {
                    use_: item.use_.clone(),
                    options: options_of(&input.raw, &input.entries, &item.seen)?,
                    stored: StoredPick {
                        key: item.stored.key.clone(),
                        effort: item.stored.effort,
                    },
                });
            }
            Some(built)
        }
    };
    Ok(RegistrySettingsSnapshotResult {
        snapshot: build_snapshot(SnapshotParts {
            providers: input.host.providers,
            kinds: input.host.kinds,
            zdr_only: input.host.zdr_only,
            test: input.host.test,
            entries: &labels,
            stored,
            uses,
        }),
    })
}
