//! Windows launch lines and shells.

use nyaaai_contract::text::ascii_lower;

use crate::env::Env;

////////////////////////////////
//  Interfaces & Types

/// What starts a Windows program.
pub struct LaunchLine {
    pub program: String,
    pub args: Vec<String>,
    /// Arguments reach Windows as written.
    pub verbatim: Option<bool>,
}

/// The shell that runs a command line.
pub struct Shell {
    pub name: ShellName,
    pub program: String,
    pub args: Vec<String>,
}

pub enum ShellName {
    Bash,
    PowerShell,
}

////////////////////////////////
//  Constants

/// Escaped before cmd.exe.
const META: &[char] = &[
    '(', ')', ']', '[', '%', '!', '^', '"', '`', '<', '>', '&', '|', ';', ',', ' ', '*', '?',
];

////////////////////////////////
//  Functions & Helpers

/// A caret before each cmd.exe metacharacter.
fn cmd_escape(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        if META.contains(&character) {
            out.push('^');
        }
        out.push(character);
    }
    out
}

/// Backslashes before a quote doubled, then the quote escaped.
fn quoted(arg: &str) -> String {
    let chars: Vec<char> = arg.chars().collect();
    let mut out = String::from("\"");
    let mut at = 0;
    while at < chars.len() {
        if chars[at] != '\\' {
            if chars[at] == '"' {
                out.push('\\');
            }
            out.push(chars[at]);
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && chars[at] == '\\' {
            at += 1;
        }
        let run = at - start;
        if at >= chars.len() {
            for _ in 0..run * 2 {
                out.push('\\');
            }
        } else if chars[at] == '"' {
            for _ in 0..run * 2 {
                out.push('\\');
            }
            out.push('\\');
            out.push('"');
            at += 1;
        } else {
            for _ in 0..run {
                out.push('\\');
            }
        }
    }
    out.push('"');
    out
}

/// A `.cmd` or `.bat` name.
fn is_shim(program: &str) -> bool {
    let chars: Vec<char> = program.chars().collect();
    let count = chars.len();
    if count < 4 || chars[count - 4] != '.' {
        return false;
    }
    let tail: String = chars[count - 3..].iter().collect();
    let ext = ascii_lower(&tail);
    ext == "cmd" || ext == "bat"
}

fn bash(file: &str) -> Shell {
    Shell {
        name: ShellName::Bash,
        program: file.to_owned(),
        args: vec!["-c".to_owned()],
    }
}

/// A trailing separator dropped.
fn strip(folder: &str) -> &str {
    folder.strip_suffix('\\').unwrap_or(folder)
}

fn join(folder: &str, rest: &str) -> String {
    format!("{}\\{}", strip(folder), rest)
}

/// `/` read as `\`, ASCII case ignored, a trailing separator dropped.
fn flat(text: &str) -> String {
    let mut read = String::new();
    for character in text.chars() {
        read.push(if character == '/' { '\\' } else { character });
    }
    let lowered = ascii_lower(&read);
    if lowered.ends_with('\\') {
        lowered[..lowered.len() - 1].to_owned()
    } else {
        lowered
    }
}

/// One folder is the other, or lies below it.
fn under(entry: &str, root: &str) -> bool {
    let one = flat(entry);
    let two = flat(root);
    one == two
        || one
            .strip_prefix(two.as_str())
            .is_some_and(|rest| rest.starts_with('\\'))
}

/// A value by name, ignoring ASCII case; the first in text order.
fn value<'a>(env: &'a Env, name: &str) -> Option<&'a str> {
    let wanted = ascii_lower(name);
    env.iter()
        .find(|(key, _)| ascii_lower(key) == wanted)
        .map(|(_, held)| held.as_str())
}

fn path_entries(env: &Env) -> Vec<&str> {
    match value(env, "PATH") {
        Some(held) => held.split(';').filter(|entry| !entry.is_empty()).collect(),
        None => Vec::new(),
    }
}

////////////////////////////////
//  Functions

/// An argument for cmd.exe, quoted and escaped twice.
pub fn cmd_argument(arg: &str) -> String {
    cmd_escape(&cmd_escape(&quoted(arg)))
}

/// A shim runs through cmd.exe; anything else as given.
pub fn launch_line(program: &str, args: &[String], windows: bool, com_spec: &str) -> LaunchLine {
    if !windows || !is_shim(program) {
        return LaunchLine {
            program: program.to_owned(),
            args: args.to_vec(),
            verbatim: None,
        };
    }
    let mut line = cmd_escape(program);
    for arg in args {
        line.push(' ');
        line.push_str(&cmd_argument(arg));
    }
    LaunchLine {
        program: com_spec.to_owned(),
        args: vec![
            "/d".to_owned(),
            "/s".to_owned(),
            "/c".to_owned(),
            format!("\"{line}\""),
        ],
        verbatim: Some(true),
    }
}

/// Which shell runs a command line on Windows.
pub fn windows_shell(env: &Env, exists: &dyn Fn(&str) -> bool, preferred: Option<&str>) -> Shell {
    if let Some(file) = preferred
        && exists(file)
    {
        return bash(file);
    }

    let folders = [
        ("ProgramFiles", "Git\\bin\\bash.exe"),
        ("ProgramFiles(x86)", "Git\\bin\\bash.exe"),
        ("LOCALAPPDATA", "Programs\\Git\\bin\\bash.exe"),
    ];
    for (name, rest) in folders {
        let Some(folder) = value(env, name) else {
            continue;
        };
        let file = join(folder, rest);
        if exists(&file) {
            return bash(&file);
        }
    }

    let entries = path_entries(env);
    for entry in &entries {
        let folder = strip(entry);
        if !exists(&join(folder, "git.exe")) {
            continue;
        }
        let parent = match folder.rfind('\\') {
            Some(at) => &folder[..at],
            None => "",
        };
        let file = join(parent, "bin\\bash.exe");
        if exists(&file) {
            return bash(&file);
        }
    }

    let root = value(env, "SystemRoot");
    let apps = value(env, "LOCALAPPDATA");
    let blocked = |entry: &str| {
        root.is_some_and(|root| under(entry, root))
            || apps.is_some_and(|apps| under(entry, &join(apps, "Microsoft\\WindowsApps")))
    };
    for entry in &entries {
        let folder = strip(entry);
        let file = join(folder, "bash.exe");
        if !exists(&file) || blocked(folder) {
            continue;
        }
        return bash(&file);
    }

    let program = match root {
        Some(root) => join(root, "System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
        None => "powershell.exe".to_owned(),
    };
    Shell {
        name: ShellName::PowerShell,
        program,
        args: vec![
            "-NoProfile".to_owned(),
            "-NonInteractive".to_owned(),
            "-Command".to_owned(),
        ],
    }
}
