//! Shells and command lines.

use std::path::Path;

use crate::env::Env;

////////////////////////////////
//  Interfaces & Types

/// What runs a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    pub name: String,
    pub program: String,
    /// Before the command line.
    pub args: Vec<String>,
}

////////////////////////////////
//  Functions & Helpers

fn is_plain(char: char) -> bool {
    char.is_ascii_alphanumeric() || "-_./:,@+".contains(char)
}

fn quoted(text: &str) -> String {
    if !text.is_empty() && text.chars().all(is_plain) {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// A file with an execute bit.
fn runnable(file: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(file)
            .is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        false
    }
}

fn sh() -> Shell {
    Shell {
        name: "sh".to_owned(),
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned()],
    }
}

////////////////////////////////
//  Functions

/// For a POSIX shell.
pub fn shell_line(program: &str, args: &[String], cwd: Option<&str>) -> String {
    let mut words = vec![quoted(program)];
    words.extend(args.iter().map(|arg| quoted(arg)));
    let command = words.join(" ");
    match cwd {
        None => command,
        // `cd` reads a dash as an option.
        Some(cwd) if cwd.starts_with('-') => {
            format!("cd {} && {command}", quoted(&format!("./{cwd}")))
        }
        Some(cwd) => format!("cd {} && {command}", quoted(cwd)),
    }
}

/// `bash` on `PATH`, else `sh`. POSIX.
pub fn find_shell(env: &Env) -> Shell {
    let path = env.get("PATH").map_or("", String::as_str);
    for folder in path.split(':') {
        // An empty entry is the working folder.
        if folder.is_empty() || !folder.starts_with('/') {
            continue;
        }
        let base = folder.strip_suffix('/').unwrap_or(folder);
        let program = format!("{base}/bash");
        if runnable(Path::new(&program)) {
            return Shell {
                name: "bash".to_owned(),
                program,
                args: vec!["-c".to_owned()],
            };
        }
    }
    sh()
}
