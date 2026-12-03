//! The provider list as a file. It holds no key.

use std::collections::HashSet;

use nyaaai_contract::id::Ids;
use nyaaai_contract::json::{Object, Value, parse_json, stringify_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::provider::ProviderEntry;
use nyaaai_contract::url::parse_url;

use super::provider_list::{Planned, Refusal};
use crate::provider::entry::parse_entry;
use crate::provider::incarnation::identity_of;

pub const PROVIDER_FILE_VERSION: f64 = 1.0;

/// Without credentials, query or fragment.
fn bare_url(text: &str) -> String {
    parse_url(text).map_or_else(
        || text.to_owned(),
        |url| format!("{}{}", url.origin, url.path),
    )
}

fn row_of(entry: &ProviderEntry) -> Option<Value> {
    let bare = ProviderEntry {
        url: entry.url.as_deref().map(bare_url),
        ..entry.clone()
    };
    let entry = parse_entry(&bare.encode())?;
    let mut row = Object::new();
    row.insert("id", Value::from(entry.id));
    row.insert("kind", Value::from(entry.kind.as_str()));
    row.insert("label", Value::from(entry.label));
    row.insert_some("plan", entry.plan.map(|plan| Value::from(plan.as_str())));
    row.insert_some("url", entry.url.map(Value::from));
    row.insert_some("extraUsage", entry.extra_usage.map(Value::from));
    Some(Value::Object(row))
}

/// An entry that would not read back is left out.
pub fn export_providers(entries: &[ProviderEntry]) -> String {
    let mut file = Object::new();
    file.insert("version", Value::from(PROVIDER_FILE_VERSION));
    file.insert(
        "providers",
        Value::Array(entries.iter().filter_map(row_of).collect()),
    );
    stringify_json(&Value::Object(file))
}

/// None unless every entry reads.
fn read_file(text: &str) -> Option<Vec<ProviderEntry>> {
    let file = parse_json(text)?;
    if file.get("version").and_then(Value::as_f64) != Some(PROVIDER_FILE_VERSION) {
        return None;
    }
    file.get("providers")?
        .as_array()?
        .iter()
        .map(parse_entry)
        .collect()
}

/// Adds what is not listed, after the stored entries; a taken id is replaced.
pub fn import_providers(stored: &[ProviderEntry], text: &str, ids: &dyn Ids) -> Planned {
    let file = read_file(text).ok_or(Refusal::Invalid)?;
    let listed: HashSet<String> = stored.iter().map(identity_of).collect();
    let mut taken: HashSet<String> = stored.iter().map(|entry| entry.id.clone()).collect();
    let mut next = stored.to_vec();
    for mut entry in file {
        if listed.contains(&identity_of(&entry)) {
            continue;
        }
        while !taken.insert(entry.id.clone()) {
            entry.id = ids.new_id();
        }
        next.push(entry);
    }
    Ok(next)
}
