//! Spawn cases: one child process, signalled as a group.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nyaaai_process::env::Env;
use nyaaai_process::spawn::{Exit, LaunchSpec, Stdin, launch, stop};
use nyaaai_process::spool::{Sink, Spool, Stream};
use nyaaai_process::threads::lock;
use nyaaai_testkit::cases::{CaseContext, Outcome};

use super::shapes::*;

/// Holds a case's output.
const CAP: usize = 1 << 20;

/// Given for a killed process to go.
const GONE: Duration = Duration::from_millis(200);

/// Digits only, and not empty.
fn digits(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|character| character.is_ascii_digit())
}

/// The last line that is not empty.
fn last_line(text: &str) -> &str {
    let mut held = "";
    for line in text.split('\n') {
        if !line.is_empty() {
            held = line;
        }
    }
    held
}

fn text_of(spool: &Spool, want: Stream) -> String {
    let mut text = String::new();
    for part in spool.read(0, CAP).parts {
        if part.stream == want {
            text.push_str(&part.text);
        }
    }
    text
}

fn exit_of(exit: Exit) -> SpawnExit {
    match exit {
        Exit::Ended { code, signal } => SpawnExit::Object1(SpawnExitObject1 {
            code: code.map(i64::from),
            signal: signal.map(i64::from),
        }),
        Exit::Failed(_) => SpawnExit::Object2(SpawnExitObject2 {
            unstarted: SpawnExitObject2Unstarted::Failed,
        }),
        Exit::Uncontained => SpawnExit::Object2(SpawnExitObject2 {
            unstarted: SpawnExitObject2Unstarted::Uncontained,
        }),
    }
}

pub fn run(input: SpawnRunInput, context: &CaseContext) -> Outcome<SpawnRunResult> {
    let sink = Arc::new(Mutex::new(Spool::new(CAP)));
    let mut env = Env::new();
    env.insert("PATH".to_owned(), std::env::var("PATH").unwrap_or_default());
    let direct = input.program.is_some();
    let spec = LaunchSpec {
        program: input.program.unwrap_or_else(|| "/bin/sh".to_owned()),
        args: if direct {
            Vec::new()
        } else {
            vec!["-c".to_owned(), input.command]
        },
        cwd: context.tmp()?.to_string_lossy().into_owned(),
        env,
        stdin: if input.stdin.is_some() {
            Stdin::Pipe
        } else {
            Stdin::None
        },
        lifeline: input.lifeline,
        sink: Some(Arc::clone(&sink) as Arc<dyn Sink>),
    };
    let child = launch(spec);
    if let Some(text) = &input.stdin {
        child.write(text.as_bytes());
        child.close_input();
    }
    let exit = match &input.stop {
        None => child.exit().wait(),
        Some(at) => {
            std::thread::sleep(Duration::from_millis(at.after_ms));
            stop(&child, Duration::from_millis(at.grace_ms))
        }
    };
    let mut out = text_of(&lock(&sink), Stream::Out);
    let err = text_of(&lock(&sink), Stream::Err);
    let tail = last_line(&out).to_owned();
    let pid: u32 = if digits(&tail) {
        tail.parse().unwrap_or(0)
    } else {
        0
    };
    let mut left_alive = None;
    if pid > 0 {
        // A pid is never reported.
        out = out.replace(&tail, "<pid>");
        std::thread::sleep(GONE);
        left_alive = Some(Path::new(&format!("/proc/{pid}")).exists());
    }
    Ok(SpawnRunResult {
        exit: exit_of(exit),
        out,
        err,
        left_alive,
    })
}
