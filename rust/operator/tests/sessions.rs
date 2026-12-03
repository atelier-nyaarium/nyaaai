#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::thread;
use std::time::Duration;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::json::parse_json;
use nyaaai_contract::shapes::sessions::{CliName, SessionRefusal};
use nyaaai_operator::cli_run::Env;
use nyaaai_operator::sessions::{
    CompactTarget, MoveTarget, SessionAt, SessionOptions, SessionSource, SessionsWhere,
    compact_above, list_sessions, move_session, read_session,
};
use nyaaai_testkit::claude_session::compacted_session;

/// It hangs on all but its version.
const CLAUDE: &str = r#"#!/bin/sh
[ "$1" = --version ] && echo "2.1.335 (Claude Code)" && exit
touch "$HOME/started"
sleep 30 & wait
"#;

const OPENCODE: &str = r#"#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") echo '{"data":[{"id":"ses_1","title":"Old","time":{"updated":1},"location":{"directory":"/gone"}}]}' ;;
"session import") cp "$5" "$HOME/imported.json" ;;
esac
"#;

const COPILOT: &str = r#"#!/bin/sh
echo 0.0.1
"#;

fn text_of(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).unwrap().flatten();
    entries
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

fn source(id: &str) -> SessionSource {
    SessionSource {
        cli: CliName::Claude,
        at: SessionAt::Id(id.to_owned()),
    }
}

fn to(cli: CliName) -> MoveTarget {
    MoveTarget {
        cli,
        folder: None,
        model: None,
    }
}

#[test]
fn lists_sessions_moves_one_and_leaves_nothing_of_a_cancelled_compaction() {
    let home = std::env::temp_dir().join(format!("nyaaai-sessions-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let home = fs::canonicalize(home).unwrap();
    let [bin, work, temp] = ["bin", "work", "temp"].map(|name| home.join(name));
    let project = home.join(".claude/projects/-work");
    for folder in [&bin, &work, &temp, &project] {
        fs::create_dir_all(folder).unwrap();
    }
    for (name, text) in [
        ("claude", CLAUDE),
        ("opencode", OPENCODE),
        ("copilot", COPILOT),
    ] {
        fs::write(bin.join(name), text).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let made = compacted_session();
    let text = String::from_utf8(made.session.bytes()).unwrap();
    let text = text.replace("\"/work\"", &format!("\"{}\"", text_of(&work)));
    fs::write(project.join("old.jsonl"), &text).unwrap();
    let options = SessionOptions {
        home: Some(text_of(&home)),
        env: Some(Env::from([
            (
                "PATH".to_owned(),
                format!("{}:/usr/bin:/bin", text_of(&bin)),
            ),
            ("TMPDIR".to_owned(), text_of(&temp)),
        ])),
        ..SessionOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();

    let listed = runtime.block_on(list_sessions(SessionsWhere::default(), options.clone()));
    let listed: Vec<_> = listed
        .into_iter()
        .map(|info| (info.id, info.folder.unwrap()))
        .collect();
    let expected = [("old", text_of(&work)), ("ses_1", "/gone".to_owned())];
    assert_eq!(listed, expected.map(|(id, folder)| (id.to_owned(), folder)));

    let moved = move_session(source("old"), to(CliName::Opencode), options.clone());
    let moved = runtime.block_on(moved).unwrap();
    let imported = parse_json(&fs::read_to_string(home.join("imported.json")).unwrap()).unwrap();
    let id = imported.get("info").unwrap().get("id").unwrap();
    assert_eq!(id.as_str(), Some(moved.id.as_str()));
    assert_eq!(moved.open.program, text_of(&bin.join("opencode")));
    assert_eq!(moved.open.args, ["--session", &moved.id, &text_of(&work)]);

    let back = move_session(source("old"), to(CliName::Claude), options.clone());
    let back = runtime.block_on(back).unwrap();
    let read = read_session(source(&back.id), options.clone());
    assert!(runtime.block_on(read).is_ok());

    let unproven = move_session(source("old"), to(CliName::Copilot), options.clone());
    let unproven = runtime.block_on(unproven).unwrap_err();
    assert_eq!(unproven.reason, SessionRefusal::UnprovenVersion);
    assert!(unproven.handoff.is_some());

    let cancel = CancelToken::new();
    let (started, seen, watched) = (home.join("started"), project.clone(), cancel.clone());
    let watcher = thread::spawn(move || {
        while !started.exists() {
            thread::sleep(Duration::from_millis(5));
        }
        let held = names_in(&seen).len();
        watched.cancel();
        held
    });
    let target = CompactTarget {
        id: "old".to_owned(),
        message_id: made.third,
        model: None,
    };
    let cancelled = SessionOptions {
        cancel: Some(cancel),
        ..options
    };
    let refused = runtime.block_on(compact_above(target, cancelled));
    assert_eq!(refused.unwrap_err().reason, SessionRefusal::Cancelled);
    assert_eq!(watcher.join().unwrap(), 2);
    assert_eq!(names_in(&project), ["old.jsonl"]);
    let kept = fs::read_to_string(project.join("old.jsonl")).unwrap();
    assert!(kept == text);
    assert!(names_in(&temp).is_empty());
    let _ = fs::remove_dir_all(home);
}
