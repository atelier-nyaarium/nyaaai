//! `/compact`, run by the CLI.

use std::io;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_process::threads::on_thread;

use super::session_summary::CompactRun;
use crate::cli_run::{CliRunOptions, Env, run_cli};

/// Ten minutes.
const COMPACT_WAIT_MS: u64 = 600_000;

/// Nothing of the person's setup but the login.
const PLAIN: &[&str] = &[
    "--safe-mode",
    "--setting-sources",
    "",
    "--strict-mcp-config",
    "--tools",
    "",
];

pub struct CompactRunOptions {
    /// The `claude` executable.
    pub cli: String,
    pub session_id: String,
    /// The folder the session's rows name.
    pub cwd: String,
    pub model: Option<String>,
    /// Ten minutes when absent.
    pub timeout_ms: Option<u64>,
    /// Scrubbed from what the CLI printed.
    pub secrets: Vec<String>,
    /// This process's own when absent.
    pub env: Option<Env>,
    /// An error once the CLI is gone.
    pub cancel: Option<CancelToken>,
}

fn arguments(options: &CompactRunOptions) -> Vec<String> {
    let mut args: Vec<String> = vec!["--print".to_owned()];
    args.extend(PLAIN.iter().map(|arg| (*arg).to_owned()));
    if let Some(model) = &options.model {
        args.push("--model".to_owned());
        args.push(model.clone());
    }
    args.push("--resume".to_owned());
    args.push(options.session_id.clone());
    args
}

pub(crate) fn compact_blocking(options: &CompactRunOptions) -> io::Result<CompactRun> {
    let ran = run_cli(&CliRunOptions {
        program: &options.cli,
        args: &|_| arguments(options),
        cwd: &options.cwd,
        env: options.env.as_ref(),
        text: None,
        input: "/compact",
        timeout_ms: options.timeout_ms.unwrap_or(COMPACT_WAIT_MS),
        cancel: options.cancel.as_ref(),
    })?;
    Ok(CompactRun {
        ok: ran.ok,
        said: ran.said(&options.secrets),
    })
}

/// Runs `/compact` on a session; settles once the CLI and its children are gone.
pub async fn run_compact(options: CompactRunOptions) -> io::Result<CompactRun> {
    on_thread(move || compact_blocking(&options)).await?
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    use nyaaai_contract::text::text_length;

    use super::*;

    /// Its model names what it does.
    const STAND_IN: &str = r#"#!/bin/sh
printf '%s\n' "$PWD" "$@" > call.txt
cat >> call.txt
case "$*" in
*leaves-a-child*) sleep 30 & exit 0 ;;
*hangs*) echo started; sleep 30 & wait ;;
*waits*) sleep 0.1; exit 0 ;;
*goes-blank*) printf 'fake-secret-0123456789%65526s' ''; exit 1 ;;
esac
printf 'x%.0s' $(seq 3000)
echo " fake-secret-0123456789: usage limit reached"
exit 1
"#;

    fn options(cli: &str, cwd: &str) -> CompactRunOptions {
        CompactRunOptions {
            cli: cli.to_owned(),
            session_id: "s-1".to_owned(),
            cwd: cwd.to_owned(),
            model: None,
            timeout_ms: None,
            secrets: Vec::new(),
            env: None,
            cancel: None,
        }
    }

    fn run(options: CompactRunOptions) -> CompactRun {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(run_compact(options)).unwrap()
    }

    fn scratch() -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("nyaaai-compact-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::canonicalize(&folder).unwrap()
    }

    #[test]
    fn hands_the_cli_its_command_says_how_it_ended_and_leaves_nothing_running() {
        let folder = scratch();
        let cwd = folder.to_str().unwrap();
        let cli = folder.join("claude");
        fs::write(&cli, STAND_IN).unwrap();
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
        let cli = cli.to_str().unwrap();

        // What is held would begin inside it.
        let mut blank = options(cli, cwd);
        blank.model = Some("goes-blank".to_owned());
        blank.secrets = vec!["fake-secret-0123456789".to_owned()];
        assert_eq!(run(blank).said, "[key]");

        let mut failing = options(cli, cwd);
        failing.secrets = vec!["fake-secret-0123456789".to_owned()];
        let failed = run(failing);
        assert!(!failed.ok);
        assert_eq!(text_length(&failed.said), 2000);
        assert!(failed.said.ends_with("x [key]: usage limit reached"));

        let call = fs::read_to_string(folder.join("call.txt")).unwrap();
        let rows: Vec<&str> = call.split('\n').collect();
        assert_eq!(rows[0], cwd);
        let tail: Vec<&str> = rows[rows.len().saturating_sub(3)..].to_vec();
        assert_eq!(tail, ["--resume", "s-1", "/compact"]);

        // A live child would hold its output open.
        let mut child = options(cli, cwd);
        child.model = Some("leaves-a-child".to_owned());
        let left = run(child);
        assert!(left.ok);
        assert_eq!(left.said, "");

        let mut hanging = options(cli, cwd);
        hanging.model = Some("hangs".to_owned());
        hanging.timeout_ms = Some(500);
        let late = run(hanging);
        assert!(!late.ok);
        assert!(late.said.starts_with("started"));

        for timeout_ms in [0, u64::MAX] {
            let mut waiting = options(cli, cwd);
            waiting.model = Some("waits".to_owned());
            waiting.timeout_ms = Some(timeout_ms);
            assert!(run(waiting).ok);
        }

        let missing = options(&folder.join("missing").to_string_lossy(), cwd);
        assert!(!run(missing).ok);
        let _ = fs::remove_dir_all(folder);
    }
}
