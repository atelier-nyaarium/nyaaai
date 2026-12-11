//! One run of an agent CLI.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::number::number_text;
use nyaaai_contract::secret::{scrub_spellings, secret_spellings};
use nyaaai_contract::text::{tail_of, trim_text};
pub use nyaaai_process::env::Env;
use nyaaai_process::spawn::{Exit, LaunchSpec, Signal, Stdin, launch};
use nyaaai_process::spool::{Sink, Stream};
use nyaaai_process::threads::lock;

const SAID_CHARS: usize = 2000;
const REPLACING: &str = ".replacing";
/// The deadline and the cancel are checked this often.
const POLL: Duration = Duration::from_millis(10);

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

/// A file's text, whole or as it was: written beside it, then renamed over it.
pub fn replace_file(file: &Path, text: &str, cancel: Option<&CancelToken>) -> io::Result<()> {
    let mut beside = file.as_os_str().to_owned();
    beside.push(REPLACING);
    let beside = PathBuf::from(beside);
    let _ = fs::remove_file(&beside);
    write_private(&beside, text, cancel)?;
    match fs::rename(&beside, file) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&beside);
            Err(error)
        }
    }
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

/// Each stream's bytes, whole.
#[derive(Default)]
struct Collected(Mutex<[Vec<u8>; 2]>);

const fn slot(stream: Stream) -> usize {
    match stream {
        Stream::Out => 0,
        Stream::Err => 1,
    }
}

impl Sink for Collected {
    fn push(&self, stream: Stream, bytes: &[u8]) {
        lock(&self.0)[slot(stream)].extend_from_slice(bytes);
    }

    fn finish(&self, _stream: Stream) {}
}

impl Collected {
    fn text(&self, stream: Stream) -> String {
        String::from_utf8_lossy(&lock(&self.0)[slot(stream)]).into_owned()
    }
}

/// Settles once the CLI and its group are gone.
fn ended(options: &CliRunOptions<'_>, args: Vec<String>, sink: Arc<Collected>) -> (bool, String) {
    let env = match options.env {
        Some(env) => env.clone(),
        None => std::env::vars_os()
            .map(|(name, value)| {
                (
                    name.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect(),
    };
    let child = launch(LaunchSpec {
        program: options.program.to_owned(),
        args,
        cwd: options.cwd.to_owned(),
        env,
        stdin: Stdin::Pipe,
        // Windows holds a tree only through a launcher.
        lifeline: cfg!(unix),
        sink: Some(sink),
    });
    // It may exit unread.
    child.write(options.input.as_bytes());
    child.close_input();

    let wait = Some(options.timeout_ms).filter(|wait| *wait > 0);
    let deadline = wait.and_then(|wait| Instant::now().checked_add(Duration::from_millis(wait)));
    let mut late = false;
    let mut stopped = false;
    let exit = loop {
        if let Some(exit) = child.exit().wait_for(POLL) {
            break exit;
        }
        if !stopped {
            late = deadline.is_some_and(|deadline| Instant::now() >= deadline);
            stopped = late || unless_cancelled(options.cancel).is_err();
            if stopped {
                child.signal(Signal::Kill);
            }
        }
    };
    let seconds = number_text(options.timeout_ms as f64 / 1000.0);
    let note = if late {
        format!("It was stopped after {seconds} seconds.")
    } else {
        String::new()
    };
    match exit {
        Exit::Ended { code, .. } => (code == Some(0), note),
        Exit::Failed(message) => (false, message),
        Exit::Uncontained => (false, note),
    }
}

/// Blocks. An error when cancelled.
pub fn run_cli(options: &CliRunOptions<'_>) -> io::Result<CliRan> {
    unless_cancelled(options.cancel)?;
    let folder = PrivateFolder::new(options.env)?;
    let held = folder.0.join("held");
    if let Some(text) = options.text {
        write_private(&held, text, options.cancel)?;
    }
    unless_cancelled(options.cancel)?;
    let output = Arc::new(Collected::default());
    let args = (options.args)(&held.to_string_lossy());
    let (ok, note) = ended(options, args, output.clone());
    // What it finished stands.
    if !ok {
        unless_cancelled(options.cancel)?;
    }
    Ok(CliRan {
        ok,
        out: output.text(Stream::Out),
        err: output.text(Stream::Err),
        note,
    })
}
