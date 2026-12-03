//! `/compact`, run by the CLI.

use std::future::Future;
use std::io::{self, Read, Write};
use std::pin::Pin;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use nyaaai_contract::number::number_text;
use nyaaai_contract::secret::{Scrubber, Spelling, scrub_spellings, secret_spellings};
use nyaaai_contract::text::{Utf8Decoder, tail_of, trim_text};

use super::session_summary::CompactRun;

/// Ten minutes.
const COMPACT_WAIT_MS: u64 = 600_000;
const SAID_CHARS: usize = 2000;
/// Its blank end is trimmed.
const HELD_CHARS: usize = 1 << 16;
/// A process apart may hold the pipes.
const DRAIN_MS: u64 = 1000;
/// A child is asked this often.
const POLL_MS: u64 = 10;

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
}

/// The newest text of a pipe, scrubbed as it comes.
struct Newest {
    held: String,
    scrubber: Scrubber,
}

impl Newest {
    fn push(&mut self, text: &str) {
        self.held.push_str(&self.scrubber.push(text));
        self.held = tail_of(&self.held, HELD_CHARS).to_owned();
    }
}

/// A pipe read on its own thread.
struct Printed {
    newest: Arc<Mutex<Newest>>,
    /// Closes with the pipe.
    open: Receiver<()>,
}

impl Printed {
    fn of(mut pipe: impl Read + Send + 'static, spellings: &[Spelling]) -> Self {
        let newest = Arc::new(Mutex::new(Newest {
            held: String::new(),
            scrubber: Scrubber::new(spellings),
        }));
        let (closes, open) = channel::<()>();
        let shared = Arc::clone(&newest);
        let push = move |text: &str| {
            shared
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .push(text);
        };
        thread::spawn(move || {
            let _closes = closes;
            let mut decoder = Utf8Decoder::new();
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(count) => push(&decoder.push(&chunk[..count])),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            push(&decoder.end());
        });
        Self { newest, open }
    }

    /// What came until the pipe closed or the deadline.
    fn text(&self, deadline: Instant) -> String {
        let _ = self
            .open
            .recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let mut newest = self
            .newest
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let end = newest.scrubber.end();
        format!("{}{end}", newest.held)
    }
}

/// Ends the CLI and everything it started.
fn end_group(child: &mut Child) {
    #[cfg(unix)]
    {
        // A shell's own `kill` needs no PATH.
        let _ = Command::new("/bin/sh")
            .arg("-c")
            .arg("kill -s KILL -- \"$1\"")
            .arg("sh")
            .arg(format!("-{}", child.id()))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

fn said_of(pieces: &[String]) -> String {
    let joined = pieces.join("\n");
    trim_text(tail_of(trim_text(&joined), SAID_CHARS)).to_owned()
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

/// Runs on its own thread, so the CLI never blocks an executor.
fn compact_blocking(options: &CompactRunOptions) -> io::Result<CompactRun> {
    let timeout_ms = options.timeout_ms.unwrap_or(COMPACT_WAIT_MS);
    let mut command = Command::new(&options.cli);
    command
        .args(arguments(options))
        .current_dir(&options.cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its children share its group.
        command.process_group(0);
    }
    let spellings: Vec<Spelling> = options
        .secrets
        .iter()
        .flat_map(|secret| secret_spellings(secret))
        .collect();
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Ok(CompactRun {
                ok: false,
                said: said_of(&[scrub_spellings(&error.to_string(), &spellings)]),
            });
        }
    };
    let err = child.stderr.take();
    let err = err.map(|pipe| Printed::of(pipe, &spellings));
    let out = child.stdout.take();
    let out = out.map(|pipe| Printed::of(pipe, &spellings));
    if let Some(mut input) = child.stdin.take() {
        // It may exit unread.
        let _ = input.write_all(b"/compact");
    }

    let deadline = Instant::now().checked_add(Duration::from_millis(timeout_ms));
    let mut late = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                end_group(&mut child);
                return Err(error);
            }
        }
        if !late && deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            late = true;
            end_group(&mut child);
        }
        thread::sleep(Duration::from_millis(POLL_MS));
    };
    // A child left running is ended too.
    end_group(&mut child);

    let drained = Instant::now() + Duration::from_millis(DRAIN_MS);
    let mut pieces: Vec<String> = [err, out]
        .into_iter()
        .flatten()
        .map(|printed| printed.text(drained))
        .filter(|text| !text.is_empty())
        .collect();
    if late {
        pieces.push(format!(
            "It was stopped after {} seconds.",
            number_text(timeout_ms as f64 / 1000.0)
        ));
    }
    Ok(CompactRun {
        ok: status.success(),
        said: said_of(&pieces),
    })
}

/// One thread's answer.
struct Answer<T> {
    state: Mutex<(Option<io::Result<T>>, Option<Waker>)>,
}

struct Joined<T> {
    answer: Arc<Answer<T>>,
}

impl<T> Future for Joined<T> {
    type Output = io::Result<T>;

    fn poll(self: Pin<&mut Self>, waker: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self
            .answer
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let (value, held) = &mut *state;
        if let Some(answer) = value.take() {
            return Poll::Ready(answer);
        }
        *held = Some(waker.waker().clone());
        Poll::Pending
    }
}

/// Runs work on another thread, awaited.
fn joined<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<Joined<T>> {
    let answer = Arc::new(Answer {
        state: Mutex::new((None, None)),
    });
    let held = Arc::clone(&answer);
    thread::Builder::new()
        .name("compact".to_owned())
        .spawn(move || {
            let value = work();
            let waker = {
                let mut state = held
                    .state
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                state.0 = Some(value);
                state.1.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        })?;
    Ok(Joined { answer })
}

/// Runs `/compact` on a session; settles once the CLI and its children are gone.
pub async fn run_compact(options: CompactRunOptions) -> io::Result<CompactRun> {
    joined(move || compact_blocking(&options))?.await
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

        let missing = options(&folder.join("missing").to_string_lossy(), cwd);
        assert!(!run(missing).ok);
        let _ = fs::remove_dir_all(folder);
    }
}
