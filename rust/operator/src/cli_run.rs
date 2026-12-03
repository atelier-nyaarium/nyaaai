//! One run of an agent CLI.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::number::number_text;
use nyaaai_contract::secret::{scrub_spellings, secret_spellings};
use nyaaai_contract::text::{tail_of, trim_text};

const SAID_CHARS: usize = 2000;
/// A child is asked this often.
const POLL: Duration = Duration::from_millis(10);

pub type Env = BTreeMap<String, String>;

pub struct CliRunOptions<'a> {
    pub program: &'a str,
    /// Takes the path that holds `text`.
    pub args: &'a dyn Fn(&str) -> Vec<String>,
    pub cwd: &'a str,
    /// This process's own when absent.
    pub env: Option<&'a Env>,
    /// Held in a private file.
    pub text: Option<&'a str>,
    /// Its standard input.
    pub input: &'a str,
    /// Zero is no deadline.
    pub timeout_ms: u64,
    pub cancel: Option<&'a CancelToken>,
}

pub struct CliRan {
    pub ok: bool,
    pub out: String,
    pub err: String,
    /// Why it did not end by itself.
    pub note: String,
}

impl CliRan {
    /// The end of what it printed, scrubbed.
    pub fn said(&self, secrets: &[String]) -> String {
        let said: Vec<&str> = [&self.err, &self.out, &self.note]
            .into_iter()
            .map(String::as_str)
            .filter(|text| !text.is_empty())
            .collect();
        let spellings: Vec<_> = secrets
            .iter()
            .flat_map(|secret| secret_spellings(secret))
            .collect();
        let clean = scrub_spellings(&said.join("\n"), &spellings);
        trim_text(tail_of(trim_text(&clean), SAID_CHARS)).to_owned()
    }
}

/// An error once cancelled.
pub fn unless_cancelled(cancel: Option<&CancelToken>) -> io::Result<()> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
    }
    Ok(())
}

pub(crate) fn private_file(file: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(file)
}

/// Only for this person.
pub(crate) fn private_folder(folder: &Path, parents: bool) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    builder.recursive(parents);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(folder)
}

/// A new file, whole or gone.
pub fn write_private(file: &Path, text: &str, cancel: Option<&CancelToken>) -> io::Result<()> {
    let mut held = private_file(file)?;
    let written = held
        .write_all(text.as_bytes())
        .and_then(|()| unless_cancelled(cancel));
    if written.is_err() {
        let _ = fs::remove_file(file);
    }
    written
}

/// Gone when dropped.
struct PrivateFolder(PathBuf);

impl PrivateFolder {
    fn new(env: Option<&Env>) -> io::Result<Self> {
        let temp = match env {
            None => std::env::temp_dir(),
            Some(env) => {
                let named = env.get("TMPDIR").or_else(|| env.get("TEMP"));
                PathBuf::from(named.map_or("/tmp", String::as_str))
            }
        };
        let folder = temp.join(format!("nyaaai-{}", RandomIds.new_id()));
        private_folder(&folder, false)?;
        Ok(Self(folder))
    }
}

impl Drop for PrivateFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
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

fn read_text(file: &Path) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(file)?.read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Settles once the CLI and its children are gone.
fn ended(
    options: &CliRunOptions<'_>,
    args: Vec<String>,
    out: File,
    err: File,
) -> io::Result<(bool, String)> {
    let mut command = Command::new(options.program);
    command
        .args(args)
        .current_dir(options.cwd)
        .stdin(Stdio::piped())
        .stdout(out)
        .stderr(err);
    if let Some(env) = options.env {
        command.env_clear().envs(env);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its children share its group.
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok((false, error.to_string())),
    };
    if let Some(mut input) = child.stdin.take() {
        // It may exit unread.
        let _ = input.write_all(options.input.as_bytes());
    }

    let wait = Some(options.timeout_ms).filter(|wait| *wait > 0);
    let deadline = wait.and_then(|wait| Instant::now().checked_add(Duration::from_millis(wait)));
    let mut late = false;
    let mut stopped = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                end_group(&mut child);
                return Err(error);
            }
        }
        if !stopped {
            late = deadline.is_some_and(|deadline| Instant::now() >= deadline);
            stopped = late || unless_cancelled(options.cancel).is_err();
            if stopped {
                end_group(&mut child);
            }
        }
        thread::sleep(POLL);
    };
    // A child left running is ended too.
    end_group(&mut child);
    let seconds = number_text(options.timeout_ms as f64 / 1000.0);
    let note = if late {
        format!("It was stopped after {seconds} seconds.")
    } else {
        String::new()
    };
    Ok((status.success(), note))
}

/// Blocks. Output goes to private files: a process apart may hold a pipe. An error when cancelled.
pub fn run_cli(options: &CliRunOptions<'_>) -> io::Result<CliRan> {
    unless_cancelled(options.cancel)?;
    let folder = PrivateFolder::new(options.env)?;
    let held = folder.0.join("held");
    if let Some(text) = options.text {
        write_private(&held, text, options.cancel)?;
    }
    let (out, err) = (folder.0.join("out"), folder.0.join("err"));
    let files = (private_file(&out)?, private_file(&err)?);
    let args = (options.args)(&held.to_string_lossy());
    let (ok, note) = ended(options, args, files.0, files.1)?;
    // What it finished stands.
    if !ok {
        unless_cancelled(options.cancel)?;
    }
    Ok(CliRan {
        ok,
        out: read_text(&out)?,
        err: read_text(&err)?,
        note,
    })
}

/// One thread's answer.
struct Answer<T> {
    state: Mutex<(Option<T>, Option<Waker>)>,
}

struct Joined<T> {
    answer: Arc<Answer<T>>,
}

impl<T> Future for Joined<T> {
    type Output = T;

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

/// Runs blocking work on its own thread, awaited.
pub async fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
    let answer = Arc::new(Answer {
        state: Mutex::new((None, None)),
    });
    let held = Arc::clone(&answer);
    thread::Builder::new()
        .name("nyaaai-cli".to_owned())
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
    Ok(Joined { answer }.await)
}
