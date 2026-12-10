//! One child process, signalled as a group.

use std::io::{self, ErrorKind, Read, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::env::Env;
use crate::spool::{Sink, Stream};
use crate::threads::{Answer, Answered, lock, start};

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    Ended {
        code: Option<i32>,
        signal: Option<i32>,
    },
    /// It never ran.
    Failed(String),
    /// Nothing would end it with this process.
    Uncontained,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stdin {
    Pipe,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

pub struct LaunchSpec {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    /// The child's whole environment.
    pub env: Env,
    pub stdin: Stdin,
    /// The group dies with this process, however it dies. POSIX only.
    pub lifeline: bool,
    /// Unread output is discarded.
    pub sink: Option<Arc<dyn Sink>>,
}

pub struct Launched {
    pid: Option<u32>,
    input: Mutex<Option<Sender<Vec<u8>>>>,
    over: Arc<AtomicBool>,
    exit: Arc<Answer<Exit>>,
}

/// Output pipes may outlive the exit; the sink does not.
struct Gate {
    sink: Mutex<Option<Arc<dyn Sink>>>,
    open: Mutex<usize>,
    closed: Condvar,
}

////////////////////////////////
//  Constants

/// Output a process outside the group holds open.
const DRAIN: Duration = Duration::from_millis(2_000);

const READ_BYTES: usize = 16 * 1024;

/// Stdin is this process's pipe: at its end the group named by `$1` is killed.
const WATCH: &str = "trap '' INT TERM HUP QUIT; read -r _; kill -s KILL -- \"-$1\"";

////////////////////////////////
//  Functions & Helpers

fn unstarted(exit: Exit) -> Launched {
    let answer = Answer::new();
    answer.set(exit);
    Launched {
        pid: None,
        input: Mutex::new(None),
        over: Arc::new(AtomicBool::new(true)),
        exit: answer,
    }
}

fn quiet(command: &mut Command) -> &mut Command {
    command.stdout(Stdio::null()).stderr(Stdio::null())
}

/// One process, not its group. POSIX only.
pub fn kill_process(pid: u32) {
    let _ = quiet(
        Command::new("/bin/sh")
            .arg("-c")
            .arg("kill -s KILL -- \"$1\"")
            .arg("sh")
            .arg(pid.to_string()),
    )
    .stdin(Stdio::null())
    .status();
}

fn signal_group(pid: u32, how: Signal) {
    if cfg!(windows) {
        // No graceful request reaches a console tree.
        let _ = quiet(Command::new("taskkill").args(["/pid", &pid.to_string(), "/T", "/F"]))
            .stdin(Stdio::null())
            .status();
        return;
    }
    let name = match how {
        Signal::Term => "TERM",
        Signal::Kill => "KILL",
    };
    // A shell's own `kill` needs no PATH.
    let _ = quiet(
        Command::new("/bin/sh")
            .arg("-c")
            .arg("kill -s \"$1\" -- \"$2\"")
            .arg("sh")
            .arg(name)
            .arg(format!("-{pid}")),
    )
    .stdin(Stdio::null())
    .status();
}

/// A child of this process, so it is reaped here.
fn watch(pid: u32) -> io::Result<Child> {
    quiet(
        Command::new("/bin/sh")
            .arg("-c")
            .arg(WATCH)
            .arg("sh")
            .arg(pid.to_string()),
    )
    .stdin(Stdio::piped())
    .spawn()
}

fn reap(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn ended(status: ExitStatus) -> Exit {
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    Exit::Ended {
        code: status.code(),
        signal,
    }
}

/// Feeds one pipe to the gate until it closes.
fn pump(
    stream: Stream,
    pipe: Option<impl Read + Send + 'static>,
    gate: &Arc<Gate>,
) -> io::Result<()> {
    let gate = Arc::clone(gate);
    start(move || {
        let mut buffer = vec![0; READ_BYTES];
        let mut pipe = pipe;
        while let Some(held) = &mut pipe {
            match held.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => gate.push(stream, &buffer[..count]),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        *lock(&gate.open) -= 1;
        gate.closed.notify_all();
    })
}

/// Writes what it is sent; a full pipe blocks it alone.
fn writer(mut input: ChildStdin) -> io::Result<Sender<Vec<u8>>> {
    let (sender, receiver) = mpsc::channel::<Vec<u8>>();
    start(move || {
        for data in receiver {
            // It may exit unread.
            if input.write_all(&data).is_err() {
                break;
            }
        }
    })?;
    Ok(sender)
}

////////////////////////////////
//  Classes

impl Gate {
    fn push(&self, stream: Stream, bytes: &[u8]) {
        if let Some(sink) = &*lock(&self.sink) {
            sink.push(stream, bytes);
        }
    }

    /// Waits for both pipes up to `limit`.
    fn finish(&self, limit: Duration) {
        drop(
            self.closed
                .wait_timeout_while(lock(&self.open), limit, |open| *open > 0),
        );
        if let Some(sink) = lock(&self.sink).take() {
            sink.finish(Stream::Out);
            sink.finish(Stream::Err);
        }
    }
}

impl Launched {
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }

    /// False once input closed or the child exited.
    pub fn write(&self, data: &[u8]) -> bool {
        !self.over.load(Ordering::SeqCst)
            && lock(&self.input)
                .as_ref()
                .is_some_and(|input| input.send(data.to_vec()).is_ok())
    }

    pub fn close_input(&self) {
        lock(&self.input).take();
    }

    /// Reaches the whole group; nothing after the exit. Blocks briefly.
    pub fn signal(&self, how: Signal) {
        if let Some(pid) = self.pid
            && !self.over.load(Ordering::SeqCst)
        {
            signal_group(pid, how);
        }
    }

    /// Set after the exit and the end of its output.
    pub fn exit(&self) -> &Answer<Exit> {
        &self.exit
    }

    pub fn exited(&self) -> Answered<Exit> {
        Answered(Arc::clone(&self.exit))
    }
}

////////////////////////////////
//  Functions

/// The child leads its own group. That group ends with it. Answers at once.
pub fn launch(spec: LaunchSpec) -> Launched {
    if spec.lifeline && cfg!(windows) {
        return unstarted(Exit::Uncontained);
    }
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .current_dir(&spec.cwd)
        .env_clear()
        .envs(&spec.env)
        .stdin(match spec.stdin {
            Stdin::Pipe => Stdio::piped(),
            Stdin::None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return unstarted(Exit::Failed(error.to_string())),
    };

    let pid = child.id();
    let over = Arc::new(AtomicBool::new(false));
    let exit = Answer::new();
    let gate = Arc::new(Gate {
        sink: Mutex::new(spec.sink),
        open: Mutex::new(2),
        closed: Condvar::new(),
    });
    let (out, err, stdin) = (child.stdout.take(), child.stderr.take(), child.stdin.take());
    // Both stay here until the waiter takes them.
    let held = Arc::new(Mutex::new((Some(child), None::<Child>)));
    let started = (|| {
        if spec.lifeline {
            lock(&held).1 = Some(watch(pid)?);
        }
        pump(Stream::Out, out, &gate)?;
        pump(Stream::Err, err, &gate)?;
        let input = stdin.map(writer).transpose()?;
        let (held, over, exit) = (Arc::clone(&held), Arc::clone(&over), Arc::clone(&exit));
        start(move || {
            let (child, watcher) = std::mem::take(&mut *lock(&held));
            let Some(mut child) = child else {
                return;
            };
            let status = child.wait();
            if cfg!(unix) {
                // The rest of its group.
                signal_group(pid, Signal::Kill);
            }
            over.store(true, Ordering::SeqCst);
            if let Some(watcher) = watcher {
                reap(watcher);
            }
            gate.finish(DRAIN);
            exit.set(match status {
                Ok(status) => ended(status),
                Err(error) => Exit::Failed(error.to_string()),
            });
        })?;
        io::Result::Ok(input)
    })();
    match started {
        Ok(input) => Launched {
            pid: Some(pid),
            input: Mutex::new(input),
            over,
            exit,
        },
        Err(error) => {
            let (child, watcher) = std::mem::take(&mut *lock(&held));
            if let Some(child) = child {
                signal_group(pid, Signal::Kill);
                reap(child);
            }
            if let Some(watcher) = watcher {
                reap(watcher);
            }
            unstarted(Exit::Failed(error.to_string()))
        }
    }
}

/// `Term`, then `Kill` after the grace period. Blocks.
pub fn stop(child: &Launched, grace: Duration) -> Exit {
    child.signal(Signal::Term);
    if let Some(exit) = child.exit().wait_for(grace) {
        return exit;
    }
    child.signal(Signal::Kill);
    child.exit().wait()
}
