//! Child environments.

use std::collections::{BTreeMap, BTreeSet};

use nyaaai_contract::order::compare_text;
use nyaaai_contract::text::ascii_upper;

////////////////////////////////
//  Interfaces & Types

pub type Env = BTreeMap<String, String>;

////////////////////////////////
//  Functions & Helpers

/// Deny lists ignore case everywhere.
fn denied_by(deny: &[impl AsRef<str>]) -> impl Fn(&str) -> bool {
    let denied: BTreeSet<String> = deny.iter().map(|name| ascii_upper(name.as_ref())).collect();
    move |name| denied.contains(&ascii_upper(name))
}

////////////////////////////////
//  Functions

/// The whole environment less `deny`.
pub fn shell_env(base: &Env, deny: &[impl AsRef<str>]) -> Env {
    let denied = denied_by(deny);
    base.iter()
        .filter(|(name, _)| !denied(name))
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// `kept` names, then `extras` over them, less `deny`. Windows names ignore case; the first spelling in text order wins.
pub fn cli_env(
    base: &Env,
    kept: &[impl AsRef<str>],
    extras: &Env,
    deny: &[impl AsRef<str>],
    windows: bool,
) -> Env {
    let key_of = |name: &str| {
        if windows {
            ascii_upper(name)
        } else {
            name.to_owned()
        }
    };
    let mut names: Vec<&String> = base.keys().collect();
    names.sort_by(|left, right| compare_text(left, right));
    let mut held: BTreeMap<String, &String> = BTreeMap::new();
    for name in names {
        held.entry(key_of(name)).or_insert(&base[name]);
    }
    let mut env = Env::new();
    let mut seen = BTreeSet::new();
    for name in kept {
        let key = key_of(name.as_ref());
        let Some(value) = held.get(&key) else {
            continue;
        };
        if seen.insert(key) {
            env.insert(name.as_ref().to_owned(), (*value).clone());
        }
    }
    let mut names: Vec<&String> = extras.keys().collect();
    names.sort_by(|left, right| compare_text(left, right));
    let mut added = BTreeSet::new();
    for name in names {
        let key = key_of(name);
        if !added.insert(key.clone()) {
            continue;
        }
        env.retain(|held, _| key_of(held) != key);
        env.insert(name.clone(), extras[name].clone());
    }
    let denied = denied_by(deny);
    env.retain(|name, _| !denied(name));
    env
}
