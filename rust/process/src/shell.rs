//! Commands as a person pastes them.

fn is_plain(char: char) -> bool {
    char.is_ascii_alphanumeric() || "-_./:,@+".contains(char)
}

fn quoted(text: &str) -> String {
    if !text.is_empty() && text.chars().all(is_plain) {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', "'\\''"))
}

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
