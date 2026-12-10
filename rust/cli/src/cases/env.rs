//! Environment cases.

use nyaaai_contract::json::Record;
use nyaaai_contract::order::compare_text;
use nyaaai_process::env::{Env, cli_env, shell_env};
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

fn env_of(base: &EnvMap) -> Env {
    base.iter()
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .collect()
}

/// Keys in one order in both languages.
fn map_of(env: &Env) -> EnvMap {
    let mut names: Vec<&String> = env.keys().collect();
    names.sort_by(|left, right| compare_text(left, right));
    let mut held = Record::new();
    for name in names {
        held.insert(name.clone(), env[name].clone());
    }
    held
}

pub fn shell(input: EnvShellInput) -> Outcome<EnvShellResult> {
    Ok(EnvShellResult {
        env: map_of(&shell_env(&env_of(&input.base), &input.deny)),
    })
}

pub fn cli(input: EnvCliInput) -> Outcome<EnvCliResult> {
    let env = cli_env(
        &env_of(&input.base),
        &input.kept,
        &env_of(&input.extras),
        &input.deny,
        input.windows,
    );
    Ok(EnvCliResult { env: map_of(&env) })
}
