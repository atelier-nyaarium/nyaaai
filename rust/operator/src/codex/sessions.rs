//! Codex's sessions, through its app server.

use std::path::Path;

use nyaaai_contract::handoff::seed_title;
use nyaaai_contract::json::{Object, Value, canonical_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::session_cut::{CutRefusal, CutRefused};
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionRead, SessionRefusal, StoreLoad,
};
use nyaaai_contract::text::{trim_text, utf8_length};
use nyaaai_contract::time::{Clock, SystemClock};

use crate::claude::session_file::session_lines;
use crate::cli_sessions::{
    CliSessions, CompactSessionTarget, Failure, MoveTarget, OpenTarget, SessionAt, SessionContext,
    WriteTarget, cannot_compact, not_installed, program_of, read_as, refusal, unknown_session,
};
use crate::codex::handoff::handoff_of_codex;
use crate::codex::rollout::{CodexRollout, codex_injected, codex_rollout};
use crate::codex::seed::{CODEX_SEED_VERSIONS, codex_compacted, codex_seed};
use crate::codex::server::{CodexSitting, codex_sitting};
use crate::handoff_reader::{HandoffOptions, row_of, rows_of, text_at, text_of_key};
use crate::prompts::SUMMARY_ASK;

/// A rollout file's lines.
pub type RolloutLines<'a> = &'a dyn Fn(&str) -> Option<Vec<String>>;

/// A thread was moved on these by hand.
const CODEX_MOVE_VERSIONS: &[&str] = &["0.164.0"];

/// A thread was compacted on these by hand.
const CODEX_COMPACT_VERSIONS: &[&str] = &["0.164.0"];

const SECOND_MS: f64 = 1000.0;
const PAGE: u64 = 200;
const MAX_PAGES: usize = 500;

const USAGE: &str = "thread/tokenUsage/updated";

/// The notice follows the resume's answer.
const USAGE_WAIT_MS: u64 = 2000;

/// Every turn with its items, oldest first.
const TURNS_ITEMS: &str = "full";
const TURNS_SORT: &str = "asc";

const TURN_ENDED: &str = "turn/completed";
pub const SUMMARY_WAIT_MS: u64 = 180_000;

/// A fork that asks for nothing and writes nothing.
const READS_ONLY: &[(&str, &str)] = &[("approvalPolicy", "never"), ("sandbox", "read-only")];

fn is_count(value: f64) -> bool {
    value.is_finite() && value.fract() == 0.0 && (0.0..=9_007_199_254_740_991.0).contains(&value)
}

/// Every row of a list that answers in pages.
fn pages(
    sitting: &dyn CodexSitting,
    method: &str,
    params: &Object,
) -> Result<Vec<Object>, Failure> {
    let mut all = Vec::new();
    let mut cursor: Option<String> = None;
    for _page in 0..MAX_PAGES {
        let mut asked = params.clone();
        asked.insert("limit", Value::Number(PAGE as f64));
        asked.insert(
            "cursor",
            cursor
                .as_ref()
                .map_or(Value::Null, |cursor| Value::from(cursor.as_str())),
        );
        let answer = sitting.call(method, Value::Object(asked))?;
        let Some(answer) = row_of(Some(&answer)) else {
            return Err(refusal(
                SessionRefusal::Damaged,
                "Codex's list does not read.",
            ));
        };
        let Some(data) = answer.get("data").and_then(Value::as_array) else {
            return Err(refusal(
                SessionRefusal::Damaged,
                "Codex's list does not read.",
            ));
        };
        all.extend(
            rows_of(Some(&Value::Array(data.to_vec())))
                .into_iter()
                .cloned(),
        );
        let next = answer.get("nextCursor").and_then(Value::as_str);
        let Some(next) = next else {
            return Ok(all);
        };
        cursor = Some(next.to_owned());
    }
    Err(refusal(SessionRefusal::Failed, "Codex's list did not end."))
}

/// Its name, else the first line of what it opened with.
fn title_of(thread: &Object) -> Option<String> {
    let name = trim_text(text_of_key(thread, "name").unwrap_or(""));
    let first = trim_text(text_of_key(thread, "preview").unwrap_or(""))
        .split('\n')
        .next()
        .unwrap_or("");
    if !name.is_empty() {
        Some(name.to_owned())
    } else if !trim_text(first).is_empty() {
        Some(trim_text(first).to_owned())
    } else {
        None
    }
}

/// Its times are whole seconds.
fn info_of(thread: Option<&Object>) -> Vec<SessionInfo> {
    let Some(thread) = thread else {
        return Vec::new();
    };
    let id = text_of_key(thread, "id");
    let folder = text_of_key(thread, "cwd").map(str::to_owned);
    let updated = thread.get("updatedAt").and_then(Value::as_f64);
    let (Some(id), Some(updated)) = (id, updated) else {
        return Vec::new();
    };
    vec![SessionInfo {
        cli: CliName::Codex,
        id: id.to_owned(),
        folder,
        title: title_of(thread),
        updated_at: (updated * SECOND_MS).floor() as i64,
    }]
}

/// Without its turns. Nothing when Codex refuses the id.
fn thread_of(sitting: &dyn CodexSitting, id: &str) -> Result<Option<Object>, Failure> {
    let mut params = Object::new();
    params.insert("threadId", Value::from(id));
    params.insert("includeTurns", Value::Bool(false));
    let answer = match sitting.call("thread/read", Value::Object(params)) {
        Ok(answer) => answer,
        Err(Failure::Refused(refused)) if refused.reason == SessionRefusal::CliRefused => {
            return Ok(None);
        }
        Err(error) => return Err(error),
    };
    Ok(row_of(answer.get("thread")).cloned())
}

fn known(sitting: &dyn CodexSitting, id: &str) -> Result<Object, Failure> {
    let thread = thread_of(sitting, id)?;
    match thread {
        Some(thread) => Ok(thread),
        None => Err(unknown_session(&CodexSessions, id)),
    }
}

/// A rollout file's lines. A read error anywhere holds none, as a file that does not open does.
fn rollout_lines(file: &str) -> Option<Vec<String>> {
    let lines = session_lines(Path::new(file)).ok()?;
    lines.collect::<Result<Vec<String>, _>>().ok()
}

/// A file that does not read holds none.
fn rollout_of(thread: &Object, lines: RolloutLines<'_>) -> CodexRollout {
    let file = text_of_key(thread, "path");
    match file.and_then(lines) {
        Some(lines) => codex_rollout(&lines),
        None => CodexRollout {
            messages: Vec::new(),
            turns: std::collections::HashMap::new(),
        },
    }
}

/// What stands after its last compaction: the turns, and the bytes of them and of the messages injected since.
/// The turn of Codex's own last compaction.
fn own_compaction(turns: &[Object]) -> Option<usize> {
    turns.iter().rposition(|turn| {
        rows_of(turn.get("items"))
            .into_iter()
            .any(|item| text_of_key(item, "type") == Some("contextCompaction"))
    })
}

/// What stands after its last compaction: the turns, and the bytes of them and of the messages injected since.
fn standing(turns: &[Object], rollout: &CodexRollout) -> (Vec<Object>, u64) {
    let at = own_compaction(turns);
    let from = at
        .and_then(|at| text_of_key(&turns[at], "id"))
        .and_then(|id| rollout.turns.get(id).copied())
        .unwrap_or(-1);
    let ids: Vec<String> = turns
        .iter()
        .filter_map(|turn| text_of_key(turn, "id").map(str::to_owned))
        .collect();
    let injected: Vec<_> = codex_injected(rollout, &ids)
        .into_iter()
        .filter(|message| message.at > from)
        .collect();
    let stands: Vec<Object> = turns[at.map_or(0, |at| at + 1)..].to_vec();
    let held: Vec<Value> = stands
        .iter()
        .map(|turn| Value::Object(turn.clone()))
        .collect();
    let bytes = injected.iter().fold(
        u64::try_from(utf8_length(&canonical_json(&Value::Array(held)))).unwrap_or(u64::MAX),
        |sum, message| {
            sum.saturating_add(u64::try_from(utf8_length(&message.text)).unwrap_or(u64::MAX))
        },
    );
    (stands, bytes)
}

/// The last request's input and the window, from a usage notice.
fn usage_of(notice: Option<&Value>) -> (Option<u64>, Option<u64>) {
    let usage = notice
        .and_then(Value::as_object)
        .and_then(|notice| notice.get("tokenUsage"))
        .and_then(Value::as_object);
    let tokens = usage
        .and_then(|usage| usage.get("last"))
        .and_then(Value::as_object)
        .and_then(|last| last.get("inputTokens"))
        .and_then(Value::as_f64)
        .filter(|value| is_count(*value))
        .map(|value| u64::try_from(value as i64).unwrap_or(0));
    let window = usage
        .and_then(|usage| usage.get("modelContextWindow"))
        .and_then(Value::as_f64)
        .filter(|value| is_count(*value) && *value > 0.0)
        .map(|value| u64::try_from(value as i64).unwrap_or(0));
    (tokens, window)
}

fn sat<T>(
    context: &SessionContext,
    work: impl FnOnce(&dyn CodexSitting) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let Some(program) = program_of(&CodexSessions, context) else {
        return Err(not_installed(&CodexSessions));
    };
    codex_sitting(&program, context, work)
}

/// Those not archived. A folder is matched whole.
pub fn codex_list(
    sitting: &dyn CodexSitting,
    folder: Option<&str>,
) -> Result<Vec<SessionInfo>, Failure> {
    let mut params = Object::new();
    params.insert("useStateDbOnly", Value::Bool(true));
    params.insert("archived", Value::Bool(false));
    if let Some(folder) = folder {
        params.insert("cwd", Value::from(folder));
    }
    let threads = pages(sitting, "thread/list", &params)?;
    Ok(threads
        .iter()
        .flat_map(|thread| info_of(Some(thread)))
        .collect())
}

pub fn codex_find(sitting: &dyn CodexSitting, id: &str) -> Result<Option<SessionInfo>, Failure> {
    Ok(info_of(thread_of(sitting, id)?.as_ref()).into_iter().next())
}

/// Its turns, and the injected messages its app server lists nowhere.
pub fn codex_read(
    sitting: &dyn CodexSitting,
    id: &str,
    lines: RolloutLines<'_>,
) -> Result<SessionRead, Failure> {
    let thread = known(sitting, id)?;
    let mut params = Object::new();
    params.insert("threadId", Value::from(id));
    params.insert("itemsView", Value::from(TURNS_ITEMS));
    params.insert("sortDirection", Value::from(TURNS_SORT));
    let turns = pages(sitting, "thread/turns/list", &params)?;
    let path =
        text_of_key(&thread, "path").map_or_else(|| format!("codex resume {id}"), str::to_owned);
    let rollout = rollout_of(&thread, lines);
    let thread_value = Value::Object(thread.clone());
    let made = handoff_of_codex(
        Some(&thread_value),
        &turns.into_iter().map(Value::Object).collect::<Vec<_>>(),
        rollout,
        &HandoffOptions {
            path: &path,
            max_bytes: None,
        },
    );
    read_as(made, text_of_key(&thread, "cwd").map(str::to_owned))
}

/// A thread started in the folder, given the seed and named. One that takes no seed or no name is deleted.
pub fn codex_write(
    sitting: &dyn CodexSitting,
    handoff: &Handoff,
    folder: &str,
    model: Option<&str>,
) -> Result<String, Failure> {
    let seed = codex_seed(handoff);
    let mut params = Object::new();
    params.insert("cwd", Value::from(folder));
    params.insert("ephemeral", Value::Bool(false));
    if let Some(model) = model {
        params.insert("model", Value::from(model));
    }
    let started = sitting.call("thread/start", Value::Object(params))?;
    let id = row_of(started.get("thread"))
        .and_then(|thread| text_of_key(thread, "id"))
        .map(str::to_owned);
    let Some(id) = id else {
        return Err(refusal(SessionRefusal::Failed, "Codex started no session."));
    };
    let made = (|| {
        let mut inject = Object::new();
        inject.insert("threadId", Value::from(id.as_str()));
        inject.insert("items", Value::Array(seed.items));
        sitting.call("thread/inject_items", Value::Object(inject))?;
        let mut name = Object::new();
        name.insert("threadId", Value::from(id.as_str()));
        name.insert("name", Value::from(seed.name));
        sitting.call("thread/name/set", Value::Object(name))
    })();
    if let Err(error) = made {
        let mut delete = Object::new();
        delete.insert("threadId", Value::from(id.as_str()));
        let _ = sitting.call("thread/delete", Value::Object(delete));
        return Err(error);
    }
    Ok(id)
}

/// A resume under the folder: the id and the history stay. Codex's own list still files it under the old folder.
pub fn codex_move(sitting: &dyn CodexSitting, id: &str, folder: &str) -> Result<(), Failure> {
    let thread = known(sitting, id)?;
    if text_of_key(&thread, "cwd") == Some(folder) {
        return Ok(());
    }
    let mut params = Object::new();
    params.insert("threadId", Value::from(id));
    params.insert("cwd", Value::from(folder));
    params.insert(
        "runtimeWorkspaceRoots",
        Value::Array(vec![Value::from(folder)]),
    );
    params.insert("excludeTurns", Value::Bool(true));
    let resumed = sitting.call("thread/resume", Value::Object(params))?;
    let now = row_of(resumed.get("thread")).and_then(|thread| text_of_key(thread, "cwd"));
    if now != Some(folder) {
        return Err(refusal(
            SessionRefusal::Failed,
            format!(
                "Codex kept session {id} in {}.",
                now.unwrap_or("another folder")
            ),
        ));
    }
    Ok(())
}

/// Its count comes with a resume, which moves the thread's time and appends a settings line.
/// No turn after its last compaction: the bytes alone, and no resume.
pub fn codex_load(
    sitting: &dyn CodexSitting,
    id: &str,
    lines: RolloutLines<'_>,
) -> Result<StoreLoad, Failure> {
    let thread = known(sitting, id)?;
    let mut params = Object::new();
    params.insert("threadId", Value::from(id));
    params.insert("itemsView", Value::from(TURNS_ITEMS));
    params.insert("sortDirection", Value::from(TURNS_SORT));
    let turns = pages(sitting, "thread/turns/list", &params)?;
    let rollout = rollout_of(&thread, lines);
    let (stands, bytes) = standing(&turns, &rollout);
    if stands.is_empty() {
        return Ok(StoreLoad {
            tokens: None,
            model: None,
            window: None,
            bytes,
        });
    }
    let mut resume = Object::new();
    resume.insert("threadId", Value::from(id));
    resume.insert("excludeTurns", Value::Bool(true));
    let resumed = sitting.call("thread/resume", Value::Object(resume))?;
    let model = text_at(Some(&resumed), "model").map(str::to_owned);
    // Another thread's notice is passed over.
    let mut notice = sitting.notice(USAGE, USAGE_WAIT_MS)?;
    while notice
        .as_ref()
        .is_some_and(|held| text_at(Some(held), "threadId") != Some(id))
    {
        notice = sitting.notice(USAGE, USAGE_WAIT_MS)?;
    }
    let (tokens, window) = usage_of(notice.as_ref());
    Ok(StoreLoad {
        tokens,
        model,
        window,
        bytes,
    })
}

/// The first turn a compaction keeps: the earliest after Codex's own last compaction whose tail fits `keep_bytes`,
/// else the last. Undefined: no turn stands after it, or nothing stands above the first.
pub fn codex_cut(turns: &[Object], rollout: &CodexRollout, keep_bytes: u64) -> Option<usize> {
    let own = own_compaction(turns);
    let mut cut: Option<usize> = None;
    let mut tail: u64 = 0;
    for at in (0..turns.len()).rev() {
        if own.is_some_and(|own| at <= own) {
            break;
        }
        let held = Value::Object(turns[at].clone());
        tail = tail
            .saturating_add(u64::try_from(utf8_length(&canonical_json(&held))).unwrap_or(u64::MAX));
        if cut.is_some() && tail > keep_bytes {
            break;
        }
        cut = Some(at);
    }
    if cut != Some(0) {
        return cut;
    }
    let ids: Vec<String> = turns
        .iter()
        .filter_map(|turn| text_of_key(turn, "id").map(str::to_owned))
        .collect();
    let starts = ids
        .first()
        .and_then(|id| rollout.turns.get(id).copied())
        .unwrap_or(i64::MAX);
    let injected = codex_injected(rollout, &ids);
    if injected.iter().any(|message| message.at < starts) {
        Some(0)
    } else {
        None
    }
}

/// The turn of a notice, if it holds one.
fn turn_of(notice: Option<&Value>) -> Option<Object> {
    row_of(notice.and_then(|notice| notice.get("turn"))).cloned()
}

/// The answer of one turn on a thread. Nothing when it does not end in `wait_ms`, or ends another way.
fn answered(
    sitting: &dyn CodexSitting,
    thread: &str,
    text: &str,
    wait_ms: u64,
) -> Result<String, Failure> {
    let mut part = Object::new();
    part.insert("type", Value::from("text"));
    part.insert("text", Value::from(text));
    let mut params = Object::new();
    params.insert("threadId", Value::from(thread));
    params.insert("input", Value::Array(vec![Value::Object(part)]));
    let started = sitting.call("turn/start", Value::Object(params))?;
    let id = row_of(Some(&started))
        .and_then(|turn| row_of(turn.get("turn")))
        .and_then(|turn| text_of_key(turn, "id"))
        .map(str::to_owned);
    let until = SystemClock
        .now_ms()
        .saturating_add(i64::try_from(wait_ms).unwrap_or(i64::MAX));
    let ended = || -> Result<Option<Object>, Failure> {
        let left = u64::try_from(until.saturating_sub(SystemClock.now_ms())).unwrap_or(0);
        Ok(turn_of(sitting.notice(TURN_ENDED, left)?.as_ref()))
    };
    // Another turn's notice is passed over.
    let mut turn = ended()?;
    while turn
        .as_ref()
        .is_some_and(|turn| text_of_key(turn, "id") != id.as_deref())
    {
        turn = ended()?;
    }
    let Some(turn) = turn else {
        return Ok(String::new());
    };
    if text_of_key(&turn, "status") != Some("completed") {
        return Ok(String::new());
    }
    let said: Vec<String> = rows_of(turn.get("items"))
        .into_iter()
        .filter(|item| text_of_key(item, "type") == Some("agentMessage"))
        .map(|item| text_of_key(item, "text").unwrap_or("").to_owned())
        .collect();
    Ok(trim_text(&said.join("\n\n")).to_owned())
}

/// A new thread that holds a summary and the turns that fit `keep_bytes`, as messages. Answers its id; the old one stays.
/// The summary is one turn on a fork of what stands above, which Codex does not keep.
/// A new thread, since a revert keeps the messages injected before a thread's first turn.
pub fn codex_compact(
    sitting: &dyn CodexSitting,
    id: &str,
    keep_bytes: u64,
    wait_ms: u64,
    lines: RolloutLines<'_>,
) -> Result<String, Failure> {
    let thread = known(sitting, id)?;
    let mut params = Object::new();
    params.insert("threadId", Value::from(id));
    params.insert("itemsView", Value::from(TURNS_ITEMS));
    params.insert("sortDirection", Value::from(TURNS_SORT));
    let turns = pages(sitting, "thread/turns/list", &params)?;
    let rollout = rollout_of(&thread, lines);
    let Some(cut) = codex_cut(&turns, &rollout, keep_bytes) else {
        return Err(cannot_compact(CutRefused {
            reason: CutRefusal::NothingAbove,
            detail: format!("Session {id} holds nothing to compact above what it keeps."),
        }));
    };
    let Some(first) = text_of_key(&turns[cut], "id").map(str::to_owned) else {
        return Err(cannot_compact(CutRefused {
            reason: CutRefusal::NothingAbove,
            detail: format!("Session {id} holds nothing to compact above what it keeps."),
        }));
    };
    let mut fork = Object::new();
    fork.insert("threadId", Value::from(id));
    fork.insert("beforeTurnId", Value::from(first.as_str()));
    fork.insert("ephemeral", Value::Bool(true));
    fork.insert("excludeTurns", Value::Bool(true));
    for (key, value) in READS_ONLY {
        fork.insert(*key, Value::from(*value));
    }
    let forked_answer = sitting.call("thread/fork", Value::Object(fork))?;
    let forked = row_of(Some(&forked_answer)).cloned();
    let above = forked
        .as_ref()
        .and_then(|forked| row_of(forked.get("thread")))
        .and_then(|thread| text_of_key(thread, "id"))
        .map(str::to_owned);
    let summary = match above {
        None => String::new(),
        Some(above) => answered(sitting, &above, SUMMARY_ASK, wait_ms)?,
    };
    if summary.is_empty() {
        return Err(cannot_compact(CutRefused {
            reason: CutRefusal::CompactFailed,
            detail: "Codex made no summary.".to_owned(),
        }));
    }
    let from = rollout.turns.get(&first).copied().unwrap_or(-1);
    let since = CodexRollout {
        messages: rollout
            .messages
            .into_iter()
            .filter(|message| message.at > from)
            .collect(),
        turns: rollout.turns,
    };
    let path =
        text_of_key(&thread, "path").map_or_else(|| format!("codex resume {id}"), str::to_owned);
    let kept: Vec<Value> = turns[cut..].iter().cloned().map(Value::Object).collect();
    let thread_value = Value::Object(thread.clone());
    let made = read_as(
        handoff_of_codex(
            Some(&thread_value),
            &kept,
            since,
            &HandoffOptions {
                path: &path,
                max_bytes: None,
            },
        ),
        None,
    )?;
    let model = forked
        .as_ref()
        .and_then(|forked| text_of_key(forked, "model"))
        .map(str::to_owned);
    let mut start = Object::new();
    start.insert_some("cwd", text_of_key(&thread, "cwd").map(Value::from));
    start.insert("ephemeral", Value::Bool(false));
    if let Some(model) = model {
        start.insert("model", Value::from(model));
    }
    let started = sitting.call("thread/start", Value::Object(start))?;
    let now = row_of(Some(&started))
        .and_then(|started| row_of(started.get("thread")))
        .and_then(|thread| text_of_key(thread, "id"))
        .map(str::to_owned);
    let Some(now) = now else {
        return Err(refusal(SessionRefusal::Failed, "Codex started no session."));
    };
    let made_items = codex_compacted(&made.handoff, &summary);
    let name = title_of(&thread).unwrap_or_else(|| seed_title(&made.handoff));
    let injected = (|| {
        let mut inject = Object::new();
        inject.insert("threadId", Value::from(now.as_str()));
        inject.insert("items", Value::Array(made_items));
        sitting.call("thread/inject_items", Value::Object(inject))?;
        let mut named = Object::new();
        named.insert("threadId", Value::from(now.as_str()));
        named.insert("name", Value::from(name));
        sitting.call("thread/name/set", Value::Object(named))
    })();
    if let Err(error) = injected {
        let mut delete = Object::new();
        delete.insert("threadId", Value::from(now.as_str()));
        let _ = sitting.call("thread/delete", Value::Object(delete));
        return Err(error);
    }
    Ok(now)
}

pub struct CodexSessions;

impl CliSessions for CodexSessions {
    fn cli(&self) -> CliName {
        CliName::Codex
    }

    fn name(&self) -> &'static str {
        "Codex"
    }

    fn command(&self) -> &'static str {
        "codex"
    }

    fn proven_versions(&self) -> &'static [&'static str] {
        CODEX_SEED_VERSIONS
    }

    fn list(
        &self,
        folder: Option<&str>,
        context: &SessionContext,
    ) -> Result<Vec<SessionInfo>, Failure> {
        let Some(program) = program_of(self, context) else {
            return Ok(Vec::new());
        };
        codex_sitting(&program, context, |sitting| codex_list(sitting, folder))
    }

    fn find(&self, id: &str, context: &SessionContext) -> Result<Option<SessionInfo>, Failure> {
        let Some(program) = program_of(self, context) else {
            return Ok(None);
        };
        if id.is_empty() {
            return Ok(None);
        }
        codex_sitting(&program, context, |sitting| codex_find(sitting, id))
    }

    fn read(&self, source: &SessionAt, context: &SessionContext) -> Result<SessionRead, Failure> {
        let SessionAt::Id(id) = source else {
            return Err(refusal(
                SessionRefusal::NotSupported,
                "Codex reads a session by its id.",
            ));
        };
        sat(context, |sitting| codex_read(sitting, id, &rollout_lines))
    }

    fn write(
        &self,
        handoff: &Handoff,
        target: &WriteTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        codex_sitting(target.program, context, |sitting| {
            codex_write(sitting, handoff, target.folder, target.model)
        })
    }

    fn open(&self, session: &OpenTarget<'_>, program: &str) -> Command {
        let mut args = vec![
            "resume".to_owned(),
            "--cd".to_owned(),
            session.folder.to_owned(),
        ];
        if let Some(model) = session.model {
            args.push("--model".to_owned());
            args.push(model.to_owned());
        }
        args.push(session.id.to_owned());
        Command {
            program: program.to_owned(),
            args,
            cwd: session.folder.to_owned(),
        }
    }

    fn moved_versions(&self) -> &'static [&'static str] {
        CODEX_MOVE_VERSIONS
    }

    fn move_to(&self, session: &MoveTarget<'_>, context: &SessionContext) -> Result<(), Failure> {
        codex_sitting(session.program, context, |sitting| {
            codex_move(sitting, session.id, session.folder)
        })
    }

    fn compacted_versions(&self) -> &'static [&'static str] {
        CODEX_COMPACT_VERSIONS
    }

    fn compact(
        &self,
        session: &CompactSessionTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        codex_sitting(session.program, context, |sitting| {
            codex_compact(
                sitting,
                session.id,
                session.keep_bytes,
                SUMMARY_WAIT_MS,
                &rollout_lines,
            )
        })
    }

    fn load(&self, id: &str, context: &SessionContext) -> Result<StoreLoad, Failure> {
        sat(context, |sitting| codex_load(sitting, id, &rollout_lines))
    }
}
