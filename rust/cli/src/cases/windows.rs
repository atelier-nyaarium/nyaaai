//! Windows launch line and shell cases.

use nyaaai_contract::json::Record;
use nyaaai_process::env::Env;
use nyaaai_process::windows::{ShellName, launch_line as make_line, windows_shell};
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

fn env_of(map: &Record<String>) -> Env {
    map.iter()
        .map(|(name, value)| (name.to_owned(), value.clone()))
        .collect()
}

pub fn launch_line(input: WindowsLaunchLineInput) -> Outcome<WindowsLaunchLineResult> {
    let line = make_line(&input.program, &input.args, input.windows, &input.com_spec);
    Ok(WindowsLaunchLineResult {
        program: line.program,
        args: line.args,
        verbatim: line.verbatim,
    })
}

pub fn shell(input: WindowsShellInput) -> Outcome<WindowsShellResult> {
    let env = env_of(&input.env);
    let exists = |file: &str| input.exists.iter().any(|held| held == file);
    let held = windows_shell(&env, &exists, input.preferred.as_deref());
    Ok(WindowsShellResult {
        name: match held.name {
            ShellName::Bash => WindowsShellResultName::Bash,
            ShellName::PowerShell => WindowsShellResultName::PowerShell,
        },
        program: held.program,
        args: held.args,
    })
}
