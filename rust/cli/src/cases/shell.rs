//! Shell cases.

use std::path::Path;

use nyaaai_process::env::Env;
use nyaaai_process::shell::{find_shell, shell_line};
use nyaaai_testkit::cases::{CaseContext, Outcome, TMP_MARK, failed};
use nyaaai_testkit::tree::plant;
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;

pub fn line(input: ShellLineInput) -> Outcome<ShellLineResult> {
    Ok(ShellLineResult {
        line: shell_line(&input.program, &input.args, input.cwd.as_deref()),
    })
}

#[cfg(unix)]
fn set_mode(file: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_file: &Path, _mode: u32) -> std::io::Result<()> {
    Ok(())
}

/// A planted folder, its `bash` executable or not.
pub fn find(input: ShellFindInput, context: &CaseContext) -> Outcome<ShellFindResult> {
    let tmp = context.tmp()?;
    plant(
        tmp,
        &[TreeEntry {
            path: "bin/bash".to_owned(),
            text: Some(String::new()),
            base64: None,
            link: None,
        }],
    )
    .map_err(failed)?;
    let mode = if input.executable { 0o755 } else { 0o644 };
    set_mode(&tmp.join("bin/bash"), mode).map_err(failed)?;
    let marked = tmp.to_string_lossy();
    let mut env = Env::new();
    env.insert("PATH".to_owned(), input.path.replace(TMP_MARK, &marked));
    let shell = find_shell(&env);
    Ok(ShellFindResult {
        shell: ShellFindResultShell {
            name: shell.name,
            program: shell.program,
            args: shell.args,
        },
    })
}
