//! Shell line cases.

use nyaaai_process::shell::shell_line;
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

pub fn line(input: ShellLineInput) -> Outcome<ShellLineResult> {
    Ok(ShellLineResult {
        line: shell_line(&input.program, &input.args, input.cwd.as_deref()),
    })
}
