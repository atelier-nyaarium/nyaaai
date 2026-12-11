#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::thread;
use std::time::Duration;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::json::{parse_json, quote_json};
use nyaaai_contract::shapes::sessions::{CliName, SessionRefusal};
use nyaaai_operator::cli_run::Env;
use nyaaai_operator::sessions::{
    CompactTarget, ConvertTarget, SessionAt, SessionOptions, SessionSource, SessionsWhere,
    compact_above, convert_session, find_session, list_sessions, move_session, read_session,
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
case "$1 $2" in
"--version ") echo "1.0.124 (GitHub Copilot CLI)" ;;
"sessions import") echo '{"sessionId":"imported"}' ;;
esac
"#;

const MOVED_CLAUDE: &str = r#"#!/bin/sh
echo "2.1.345 (Claude Code)"
"#;

/// `$HOME/at` names the folder of its one session. `ses_2` has a subagent running. No import lands in `$HOME/full`.
const MOVED_OPENCODE: &str = r#"#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") case "$3" in
	*/active) echo '{"data":{"ses_3":{"type":"running"}}}' ;;
	*/ses_3) echo '{"data":{"id":"ses_3","parentID":"ses_2"}}' ;;
	*) [ -f "$HOME/at" ] || exit 1
		printf '{"data":{"id":"ses_1","time":{"updated":1},"location":{"directory":"%s"}}}' "$(cat "$HOME/at")" ;;
	esac ;;
"session export") echo '{"info":{"id":"ses_1"},"messages":[]}' ;;
"session delete") rm "$HOME/at" ;;
"session import") [ "$4" = "$HOME/full" ] || printf %s "$4" > "$HOME/at" ;;
esac
"#;

/// Its second export of the session has no messages.
const LOSSY_OPENCODE: &str = r#"#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") case "$3" in
	*/active) echo '{"data":{}}' ;;
	*) [ -f "$HOME/at" ] || exit 1
		printf '{"data":{"id":"ses_1","time":{"updated":1},"location":{"directory":"%s"}}}' "$(cat "$HOME/at")" ;;
	esac ;;
"session export") if [ -f "$HOME/again" ]; then
		echo '{"info":{"id":"ses_1"},"messages":[]}'
	else
		echo 1 > "$HOME/again"
		echo '{"info":{"id":"ses_1"},"messages":[{"id":"m1"},{"id":"m2"}]}'
	fi ;;
"session delete") rm "$HOME/at" ;;
"session import") printf %s "$4" > "$HOME/at" ;;
esac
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

fn to(cli: CliName) -> ConvertTarget {
    ConvertTarget {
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
    let [bin, work, temp, elsewhere] =
        ["bin", "work", "temp", "elsewhere"].map(|name| home.join(name));
    let project = home.join(".claude/projects/-work");
    for folder in [&bin, &work, &temp, &elsewhere, &project] {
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

    let moved = convert_session(source("old"), to(CliName::Opencode), options.clone());
    let moved = runtime.block_on(moved).unwrap();
    let imported = parse_json(&fs::read_to_string(home.join("imported.json")).unwrap()).unwrap();
    let id = imported.get("info").unwrap().get("id").unwrap();
    assert_eq!(id.as_str(), Some(moved.id.as_str()));
    assert_eq!(moved.open.program, text_of(&bin.join("opencode")));
    assert_eq!(moved.open.args, ["--session", &moved.id, &text_of(&work)]);

    let back = convert_session(source("old"), to(CliName::Claude), options.clone());
    let back = runtime.block_on(back).unwrap();
    let read = read_session(source(&back.id), options.clone());
    assert!(runtime.block_on(read).is_ok());

    let copied = convert_session(source("old"), to(CliName::Copilot), options.clone());
    let copied = runtime.block_on(copied).unwrap();
    assert_eq!(copied.id, "imported");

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
        ..options.clone()
    };
    let refused = runtime.block_on(compact_above(target, cancelled));
    assert_eq!(refused.unwrap_err().reason, SessionRefusal::Cancelled);
    assert_eq!(watcher.join().unwrap(), 2);
    assert_eq!(names_in(&project), ["old.jsonl"]);
    let kept = fs::read_to_string(project.join("old.jsonl")).unwrap();
    assert!(kept == text);
    assert!(names_in(&temp).is_empty());
    let moved_back = move_session(
        CliName::Claude,
        "old".to_owned(),
        text_of(&elsewhere),
        options.clone(),
    );
    let moved_back = runtime.block_on(moved_back).unwrap();
    assert_eq!(moved_back.id, "old");
    let _ = fs::remove_dir_all(home);
}

#[test]
fn moves_a_session_to_another_folder_under_its_id_and_back_when_the_folder_does_not_take_it() {
    let home = std::env::temp_dir().join(format!("nyaaai-session-moves-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let home = fs::canonicalize(home).unwrap();
    let below = |name: &str| home.join(name);
    let [bin, a, b, full] = ["bin", "a", "b", "full"].map(below);
    let a_text = text_of(&a);
    let project_name: String = a_text
        .chars()
        .map(|held| {
            if held.is_ascii_alphanumeric() {
                held
            } else {
                '-'
            }
        })
        .collect();
    let project = home.join(".claude/projects").join(project_name);
    for folder in [&bin, &a, &b, &full, &project] {
        fs::create_dir_all(folder).unwrap();
    }
    for (name, text) in [("claude", MOVED_CLAUDE), ("opencode", MOVED_OPENCODE)] {
        fs::write(bin.join(name), text).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::write(
        project.join("s1.jsonl"),
        format!("{{\"type\":\"user\",\"cwd\":{}}}\n", quote_json(&a_text)),
    )
    .unwrap();
    fs::write(home.join("at"), &a_text).unwrap();
    let options = SessionOptions {
        home: Some(text_of(&home)),
        env: Some(Env::from([(
            "PATH".to_owned(),
            format!("{}:/usr/bin:/bin", text_of(&bin)),
        )])),
        ..SessionOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let folder_of = |cli: CliName, id: &str| {
        let found = find_session(cli, id, options.clone());
        runtime.block_on(found).and_then(|info| info.folder)
    };

    let claude = {
        let moved = move_session(
            CliName::Claude,
            "s1".to_owned(),
            text_of(&b),
            options.clone(),
        );
        runtime.block_on(moved).unwrap()
    };
    assert_eq!(claude.folder, text_of(&b));
    assert_eq!(claude.open.program, text_of(&bin.join("claude")));
    assert_eq!(claude.open.args, ["--resume", "s1"]);
    assert_eq!(claude.open.cwd, text_of(&b));
    assert_eq!(folder_of(CliName::Claude, "s1"), Some(text_of(&b)));

    let open_code = {
        let moved = move_session(
            CliName::Opencode,
            "ses_1".to_owned(),
            text_of(&b),
            options.clone(),
        );
        runtime.block_on(moved).unwrap()
    };
    assert_eq!(open_code.open.program, text_of(&bin.join("opencode")));
    assert_eq!(open_code.open.args, ["--session", "ses_1", &text_of(&b)]);
    assert_eq!(open_code.open.cwd, text_of(&b));
    assert_eq!(folder_of(CliName::Opencode, "ses_1"), Some(text_of(&b)));

    let full_held = move_session(
        CliName::Opencode,
        "ses_1".to_owned(),
        text_of(&full),
        options.clone(),
    );
    let failed = runtime.block_on(full_held).unwrap_err();
    assert_eq!(failed.reason, SessionRefusal::Failed);
    assert_eq!(folder_of(CliName::Opencode, "ses_1"), Some(text_of(&b)));

    let started_others = move_session(
        CliName::Opencode,
        "ses_2".to_owned(),
        text_of(&a),
        options.clone(),
    );
    let refused = runtime.block_on(started_others).unwrap_err();
    assert_eq!(refused.reason, SessionRefusal::NotSupported);

    let gone = move_session(
        CliName::Opencode,
        "ses_1".to_owned(),
        text_of(&home.join("none")),
        options.clone(),
    );
    let refused = runtime.block_on(gone).unwrap_err();
    assert_eq!(refused.reason, SessionRefusal::NotFound);
    assert_eq!(folder_of(CliName::Opencode, "ses_1"), Some(text_of(&b)));

    let _ = fs::remove_dir_all(home);
}

#[test]
fn refuses_a_copilot_move_whose_workspace_names_no_folder() {
    let home = std::env::temp_dir().join(format!("nyaaai-copilot-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let home = fs::canonicalize(home).unwrap();
    let [bin, b] = ["bin", "b"].map(|name| home.join(name));
    let store = home.join(".copilot/session-state/c1");
    for folder in [&bin, &b, &store] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(bin.join("copilot"), COPILOT).unwrap();
    fs::set_permissions(bin.join("copilot"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(store.join("events.jsonl"), "").unwrap();
    let text = "name: kept\n";
    fs::write(store.join("workspace.yaml"), text).unwrap();
    let options = SessionOptions {
        home: Some(text_of(&home)),
        env: Some(Env::from([(
            "PATH".to_owned(),
            format!("{}:/usr/bin:/bin", text_of(&bin)),
        )])),
        ..SessionOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let moved = move_session(CliName::Copilot, "c1".to_owned(), text_of(&b), options);
    let refused = runtime.block_on(moved).unwrap_err();
    assert_eq!(refused.reason, SessionRefusal::Damaged);
    assert_eq!(
        fs::read_to_string(store.join("workspace.yaml")).unwrap(),
        text
    );
    let _ = fs::remove_dir_all(home);
}

#[test]
fn refuses_a_claude_move_whose_rows_name_no_folder() {
    let home = std::env::temp_dir().join(format!("nyaaai-claude-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let home = fs::canonicalize(home).unwrap();
    let [bin, b] = ["bin", "b"].map(|name| home.join(name));
    let project = home.join(".claude/projects/-x");
    for folder in [&bin, &b, &project] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(bin.join("claude"), MOVED_CLAUDE).unwrap();
    fs::set_permissions(bin.join("claude"), fs::Permissions::from_mode(0o755)).unwrap();
    let source = project.join("s2.jsonl");
    let text = "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"x\"},\"uuid\":\"u1\",\"sessionId\":\"s2\"}\n";
    fs::write(&source, text).unwrap();
    let options = SessionOptions {
        home: Some(text_of(&home)),
        env: Some(Env::from([(
            "PATH".to_owned(),
            format!("{}:/usr/bin:/bin", text_of(&bin)),
        )])),
        ..SessionOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let moved = move_session(CliName::Claude, "s2".to_owned(), text_of(&b), options);
    let refused = runtime.block_on(moved).unwrap_err();
    assert_eq!(refused.reason, SessionRefusal::Damaged);
    assert_eq!(fs::read_to_string(&source).unwrap(), text);
    assert_eq!(names_in(&project), ["s2.jsonl"]);
    let _ = fs::remove_dir_all(home);
}

#[test]
fn puts_a_session_back_when_opencode_reexports_fewer_messages() {
    let home = std::env::temp_dir().join(format!("nyaaai-opencode-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).unwrap();
    let home = fs::canonicalize(home).unwrap();
    let [bin, a, b] = ["bin", "a", "b"].map(|name| home.join(name));
    for folder in [&bin, &a, &b] {
        fs::create_dir_all(folder).unwrap();
    }
    fs::write(bin.join("opencode"), LOSSY_OPENCODE).unwrap();
    fs::set_permissions(bin.join("opencode"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(home.join("at"), text_of(&a)).unwrap();
    let options = SessionOptions {
        home: Some(text_of(&home)),
        env: Some(Env::from([(
            "PATH".to_owned(),
            format!("{}:/usr/bin:/bin", text_of(&bin)),
        )])),
        ..SessionOptions::default()
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let moved = move_session(
        CliName::Opencode,
        "ses_1".to_owned(),
        text_of(&b),
        options.clone(),
    );
    let refused = runtime.block_on(moved).unwrap_err();
    assert_eq!(refused.reason, SessionRefusal::Failed);
    let found = runtime.block_on(find_session(CliName::Opencode, "ses_1", options));
    assert_eq!(found.and_then(|info| info.folder), Some(text_of(&a)));
    let _ = fs::remove_dir_all(home);
}
