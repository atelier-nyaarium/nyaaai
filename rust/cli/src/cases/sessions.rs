//! Session store cases.

use std::fs::File;
use std::path::Path;
use std::time::UNIX_EPOCH;

use std::cell::RefCell;
use std::collections::VecDeque;

use nyaaai_contract::id::CountedIds;
use nyaaai_contract::json::{Value, canonical_json, parse_json};
use nyaaai_contract::shapes::sessions::{CliName, SessionInfo, SessionRefusal, SessionRefused};
use nyaaai_contract::time::SteppedClock;
use nyaaai_operator::cli_run::Env;
use nyaaai_operator::cli_sessions::{Failure, MoveTarget, OpenTarget, SessionContext};
use nyaaai_operator::codex::server::CodexSitting;
use nyaaai_operator::codex::sessions::{
    RolloutLines, SUMMARY_WAIT_MS, codex_compact, codex_find, codex_list, codex_load, codex_move,
    codex_read, codex_write,
};
use nyaaai_operator::copilot::compact::{CopilotCompactPorts, copilot_compacted, copilot_cut};
use nyaaai_operator::opencode::compact::{
    OpenCodeCompactPorts, OpenCodeSummary, open_code_clone, open_code_compacted, open_code_cut,
    open_code_summary as summary_of,
};
use nyaaai_operator::rpc::{
    RpcId, RpcLine, RpcSpec, rpc_line, rpc_lines, rpc_notice, rpc_peer as start_rpc_peer,
    rpc_refusal, rpc_request,
};
use nyaaai_operator::session_load::{
    NO_LOAD, claude_row_load, copilot_row_load, is_loaded, keep_bytes_of, load_of as estimate_of,
    open_code_load,
};
use nyaaai_operator::sessions::{
    SessionAt, SessionOptions, SessionSource, SessionsWhere, cli_sessions, list_sessions,
    read_session, session_load, session_messages,
};
use nyaaai_testkit::cases::{CaseContext, Outcome, block_on, failed};
use nyaaai_testkit::tree::{dumped, plant};
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;

/// No CLI is installed; every file has one time.
fn home_of(
    context: &CaseContext,
    tree: &[TreeEntry],
    elsewhere: bool,
) -> Outcome<(String, SessionOptions)> {
    let root = context.tmp()?;
    plant(root, tree).map_err(failed)?;
    for entry in tree.iter().filter(|entry| entry.text.is_some()) {
        File::options()
            .write(true)
            .open(root.join(&entry.path))
            .and_then(|file| file.set_modified(UNIX_EPOCH))
            .map_err(failed)?;
    }
    let home = root.to_string_lossy().into_owned();
    let mut env = Env::new();
    if elsewhere {
        for (name, below) in [("CLAUDE_CONFIG_DIR", "claude"), ("COPILOT_HOME", "copilot")] {
            env.insert(name.to_owned(), format!("{home}/elsewhere/{below}"));
        }
    }
    let options = SessionOptions {
        home: Some(home.clone()),
        env: Some(env),
        ..SessionOptions::default()
    };
    Ok((home, options))
}

pub fn list(input: SessionsListInput, context: &CaseContext) -> Outcome<SessionsListResult> {
    let (_, options) = home_of(context, &input.tree, input.elsewhere.is_some())?;
    let within = SessionsWhere {
        cli: input.cli,
        folder: input.folder,
    };
    let mut sessions: Vec<SessionInfo> = block_on(list_sessions(within, options))?;
    sessions.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(SessionsListResult { sessions })
}

pub fn read(input: SessionsReadInput, context: &CaseContext) -> Outcome<SessionsReadResult> {
    let (home, options) = home_of(context, &input.tree, false)?;
    let source = SessionSource {
        cli: input.cli,
        at: match input.file {
            Some(()) => SessionAt::File(format!("{home}/{}", input.id)),
            None => SessionAt::Id(input.id),
        },
    };
    let result = match block_on(read_session(source, options))? {
        Ok(read) => SessionsReadResultResult::SessionRead(read),
        Err(refused) => SessionsReadResultResult::SessionRefused(*refused),
    };
    Ok(SessionsReadResult { result })
}

pub fn messages(
    input: SessionsMessagesInput,
    context: &CaseContext,
) -> Outcome<SessionsMessagesResult> {
    let (_, options) = home_of(context, &input.tree, false)?;
    let said = block_on(session_messages(input.cli, &input.id, options))?;
    Ok(match said {
        Ok(messages) => SessionsMessagesResult {
            messages,
            refused: None,
        },
        Err(refused) => SessionsMessagesResult {
            messages: Vec::new(),
            refused: Some(*refused),
        },
    })
}

/// One CLI's move, with no version asked.
pub fn move_(input: SessionsMoveInput, context: &CaseContext) -> Outcome<SessionsMoveResult> {
    let (home, options) = home_of(context, &input.tree, false)?;
    let held = SessionContext {
        home: home.clone(),
        env: Env::from([("HOME".to_owned(), home.clone())]),
        programs: Vec::new(),
        timeout_ms: None,
        cancel: None,
        secrets: Vec::new(),
    };
    let sessions = cli_sessions(input.cli);
    let target = MoveTarget {
        id: &input.id,
        folder: &input.folder,
        program: "",
    };
    let refused = match sessions.move_to(&target, &held) {
        Ok(()) => None,
        Err(Failure::Refused(refused)) => Some(*refused),
        Err(Failure::Io(error)) => return Err(failed(error)),
    };
    let mut found = block_on(list_sessions(SessionsWhere::default(), options))?;
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(SessionsMoveResult {
        tree: dumped(Path::new(&home), "").map_err(failed)?,
        sessions: found,
        refused,
    })
}

/// A store's record as the load reader takes it: rows for Claude Code and Copilot, an export and a model list for OpenCode.
pub fn store_load(input: SessionsStoreLoadInput) -> Outcome<SessionsStoreLoadResult> {
    let lines = input.lines.unwrap_or_default();
    let text = input.text.unwrap_or_default();
    let models = parse_json(&input.models.unwrap_or_else(|| "null".to_owned()));
    let held = if input.cli == CliName::Opencode {
        open_code_load(&text, models.as_ref())
    } else if input.cli == CliName::Claude {
        lines
            .iter()
            .fold(NO_LOAD, |held, line| claude_row_load(held, line))
    } else {
        lines
            .iter()
            .fold(NO_LOAD, |held, line| copilot_row_load(held, line))
    };
    Ok(SessionsStoreLoadResult { held })
}

/// An OpenCode export cut for a compaction, the clone above the cut, and the export with a summary in. Ids append counts.
pub fn open_code_compact(
    input: SessionsOpenCodeCompactInput,
) -> Outcome<SessionsOpenCodeCompactResult> {
    let Some(cut) = open_code_cut(&input.text, input.keep_bytes) else {
        return Ok(SessionsOpenCodeCompactResult {
            keep_id: None,
            above: None,
            model: None,
            clone: None,
            compacted: None,
        });
    };
    let ids = CountedIds::new("n");
    let clock = SteppedClock::new(1_794_535_200_000, 0);
    let ports = OpenCodeCompactPorts {
        ids: &ids,
        clock: &clock,
    };
    Ok(SessionsOpenCodeCompactResult {
        keep_id: Some(cut.keep_id.clone()),
        above: Some(i64::try_from(cut.above.len()).unwrap_or(i64::MAX)),
        model: cut.model.clone(),
        clone: Some(open_code_clone(&input.text, &cut, &ids)),
        compacted: Some(open_code_compacted(
            &input.text,
            &cut,
            &input.summary,
            &ports,
        )),
    })
}

/// What OpenCode's own compaction left in a clone's export, past the messages it began with.
pub fn open_code_summary(
    input: SessionsOpenCodeSummaryInput,
) -> Outcome<SessionsOpenCodeSummaryResult> {
    let standing = usize::try_from(input.standing).unwrap_or(usize::MAX);
    Ok(match summary_of(&input.text, standing) {
        OpenCodeSummary::Summary(summary) => SessionsOpenCodeSummaryResult {
            summary: Some(summary),
            failed: None,
        },
        OpenCodeSummary::Failed => SessionsOpenCodeSummaryResult {
            summary: None,
            failed: Some(()),
        },
        OpenCodeSummary::Pending => SessionsOpenCodeSummaryResult {
            summary: None,
            failed: None,
        },
    })
}

pub fn copilot_compact(
    input: SessionsCopilotCompactInput,
) -> Outcome<SessionsCopilotCompactResult> {
    let Some(cut) = copilot_cut(&input.lines, input.keep_bytes) else {
        return Ok(SessionsCopilotCompactResult {
            from: None,
            keep: None,
            compacted: None,
        });
    };
    let ids = CountedIds::new("n");
    let clock = SteppedClock::new(1_794_535_200_000, 0);
    let ports = CopilotCompactPorts {
        ids: &ids,
        clock: &clock,
    };
    Ok(SessionsCopilotCompactResult {
        from: Some(i64::try_from(cut.from).unwrap_or(i64::MAX)),
        keep: Some(i64::try_from(cut.keep).unwrap_or(i64::MAX)),
        compacted: Some(copilot_compacted(
            &input.lines,
            &cut,
            &input.summary,
            &ports,
        )),
    })
}

/// Whether a load compacts, and the bytes its window keeps.
pub fn compact_share(input: SessionsCompactShareInput) -> Outcome<SessionsCompactShareResult> {
    Ok(SessionsCompactShareResult {
        loaded: is_loaded(input.tokens, input.window),
        keep_bytes: keep_bytes_of(input.window),
    })
}

/// A stream of JSON lines, and what each line means.
pub fn rpc_read(input: SessionsRpcReadInput) -> Outcome<SessionsRpcReadResult> {
    let mut rest = String::new();
    let mut read = Vec::new();
    for chunk in input.chunks {
        let split = rpc_lines(&rest, &chunk);
        rest = split.rest;
        for text in split.lines {
            read.push(match rpc_line(&text) {
                RpcLine::Answer { id, result } => SessionsRpcReadResultReadItem {
                    kind: SessionsRpcReadResultReadItemKind::Answer,
                    id: Some(SessionsRpcReadResultReadItemId::Number(id)),
                    method: None,
                    message: None,
                    code: None,
                    held: Some(canonical_json(&result)),
                },
                RpcLine::Refused { id, message, code } => SessionsRpcReadResultReadItem {
                    kind: SessionsRpcReadResultReadItemKind::Refused,
                    id: Some(SessionsRpcReadResultReadItemId::Number(id)),
                    method: None,
                    message: Some(message),
                    code,
                    held: None,
                },
                RpcLine::Notice { method, params } => SessionsRpcReadResultReadItem {
                    kind: SessionsRpcReadResultReadItemKind::Notice,
                    id: None,
                    method: Some(method),
                    message: None,
                    code: None,
                    held: Some(canonical_json(&params)),
                },
                RpcLine::Request { id, method, params } => SessionsRpcReadResultReadItem {
                    kind: SessionsRpcReadResultReadItemKind::Request,
                    id: Some(match id {
                        RpcId::Text(held) => SessionsRpcReadResultReadItemId::Text(held),
                        RpcId::Number(held) => SessionsRpcReadResultReadItemId::Number(held),
                    }),
                    method: Some(method),
                    message: None,
                    code: None,
                    held: Some(canonical_json(&params)),
                },
                RpcLine::Other => SessionsRpcReadResultReadItem {
                    kind: SessionsRpcReadResultReadItemKind::Other,
                    id: None,
                    method: None,
                    message: None,
                    code: None,
                    held: None,
                },
            });
        }
    }
    Ok(SessionsRpcReadResult { read, rest })
}

/// The lines a host writes. `params` is JSON.
pub fn rpc_write(input: SessionsRpcWriteInput) -> Outcome<SessionsRpcWriteResult> {
    let params = parse_json(&input.params).unwrap_or(Value::Null);
    let peer = match input.peer {
        SessionsRpcWriteInputPeer::Text(held) => RpcId::Text(held),
        SessionsRpcWriteInputPeer::Number(held) => RpcId::Number(held),
    };
    Ok(SessionsRpcWriteResult {
        request: rpc_request(input.id as f64, &input.method, params.clone()),
        notice: rpc_notice(&input.method, params),
        refusal: rpc_refusal(&peer),
    })
}

/// A peer run by `/bin/sh -c`, and how each step in order ended: a canonical JSON answer, or the failure's kind and message.
pub fn rpc_peer(input: SessionsRpcPeerInput) -> Outcome<SessionsRpcPeerResult> {
    let peer = start_rpc_peer(RpcSpec {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), input.script],
        cwd: "/".to_owned(),
        env: Env::new(),
        lifeline: true,
    });
    let mut ends = Vec::new();
    for step in input.steps {
        match step.do_ {
            SessionsRpcPeerInputStepsItemDo::Notify => {
                peer.notify(&step.method, Value::Null);
                ends.push("sent".to_owned());
            }
            SessionsRpcPeerInputStepsItemDo::Call => {
                ends.push(
                    match peer.call(&step.method, Value::Null, step.timeout_ms) {
                        Ok(value) => canonical_json(&value),
                        Err(error) => format!("{}: {}", error.kind.as_str(), error.message),
                    },
                );
            }
            SessionsRpcPeerInputStepsItemDo::Notice => {
                ends.push(match peer.notice(&step.method, step.timeout_ms) {
                    Ok(value) => canonical_json(&value),
                    Err(error) => format!("{}: {}", error.kind.as_str(), error.message),
                });
            }
        }
    }
    peer.close();
    Ok(SessionsRpcPeerResult { ends })
}

/// A scripted app server: answers in order, notices taken by method.
struct ScriptedSitting {
    answers: RefCell<VecDeque<SessionsCodexStoreInputAnswersItem>>,
    notices: RefCell<Vec<SessionsCodexStoreInputNoticesItem>>,
    asked: RefCell<Vec<String>>,
}

fn case_refused(reason: SessionRefusal, detail: String) -> Failure {
    Failure::Refused(Box::new(SessionRefused {
        reason,
        detail,
        cut: None,
        handoff: None,
    }))
}

impl CodexSitting for ScriptedSitting {
    fn call(&self, method: &str, params: Value) -> Result<Value, Failure> {
        self.asked
            .borrow_mut()
            .push(format!("{method} {}", canonical_json(&params)));
        let next = self.answers.borrow_mut().pop_front();
        let Some(next) = next else {
            return Err(case_refused(
                SessionRefusal::Failed,
                format!("Unscripted: {method}"),
            ));
        };
        if next.method != method {
            return Err(case_refused(
                SessionRefusal::Failed,
                format!("Unscripted: {method}"),
            ));
        }
        if let Some(refused) = next.refused {
            return Err(case_refused(
                SessionRefusal::CliRefused,
                format!("Codex refused: {refused}"),
            ));
        }
        Ok(next
            .result
            .as_deref()
            .and_then(parse_json)
            .unwrap_or(Value::Null))
    }

    fn notice(&self, method: &str, _wait_ms: u64) -> Result<Option<Value>, Failure> {
        self.asked.borrow_mut().push(format!("notice {method}"));
        let mut notices = self.notices.borrow_mut();
        let at = notices.iter().position(|held| held.method == method);
        let Some(at) = at else {
            return Ok(None);
        };
        let held = notices.remove(at);
        Ok(Some(parse_json(&held.params).unwrap_or(Value::Null)))
    }
}

fn codex_made(
    call: SessionsCodexStoreInputCall,
    sitting: &dyn CodexSitting,
    lines: RolloutLines<'_>,
) -> Result<SessionsCodexStoreResult, Failure> {
    let mut made = SessionsCodexStoreResult {
        listed: None,
        found: None,
        read: None,
        written: None,
        load: None,
        compacted: None,
        asked: Vec::new(),
        refused: None,
    };
    match call {
        SessionsCodexStoreInputCall::List(held) => {
            made.listed = Some(codex_list(sitting, held.folder.as_deref())?);
        }
        SessionsCodexStoreInputCall::Find(held) => {
            made.found = codex_find(sitting, &held.id)?;
        }
        SessionsCodexStoreInputCall::Read(held) => {
            made.read = Some(codex_read(sitting, &held.id, lines)?);
        }
        SessionsCodexStoreInputCall::Write(held) => {
            made.written = Some(codex_write(
                sitting,
                &held.handoff,
                &held.folder,
                held.model.as_deref(),
            )?);
        }
        SessionsCodexStoreInputCall::Move(held) => {
            codex_move(sitting, &held.id, &held.folder)?;
        }
        SessionsCodexStoreInputCall::Load(held) => {
            made.load = Some(codex_load(sitting, &held.id, lines)?);
        }
        SessionsCodexStoreInputCall::Compact(held) => {
            made.compacted = Some(codex_compact(
                sitting,
                &held.id,
                held.keep_bytes,
                SUMMARY_WAIT_MS,
                lines,
            )?);
        }
    }
    Ok(made)
}

/// One call of the store. `asked` is each request as its method and canonical params,
/// and each notice waited for as `notice` and its method. A rollout file not given does not read.
pub fn codex_store(input: SessionsCodexStoreInput) -> Outcome<SessionsCodexStoreResult> {
    let sitting = ScriptedSitting {
        answers: RefCell::new(input.answers.into_iter().collect()),
        notices: RefCell::new(input.notices),
        asked: RefCell::new(Vec::new()),
    };
    let rollouts = input.rollouts;
    let lines = |file: &str| {
        rollouts
            .iter()
            .find(|rollout| rollout.file == file)
            .map(|rollout| rollout.lines.clone())
    };
    let made = codex_made(input.call, &sitting, &lines);
    let asked = sitting.asked.into_inner();
    match made {
        Ok(made) => Ok(SessionsCodexStoreResult { asked, ..made }),
        Err(Failure::Refused(refused)) => Ok(SessionsCodexStoreResult {
            listed: None,
            found: None,
            read: None,
            written: None,
            load: None,
            compacted: None,
            asked,
            refused: Some(*refused),
        }),
        Err(Failure::Io(error)) => Err(error.to_string()),
    }
}

pub fn load_of(input: SessionsLoadOfInput) -> Outcome<SessionsLoadOfResult> {
    Ok(SessionsLoadOfResult {
        load: estimate_of(&input.held, &input.windows),
    })
}

/// A session's load from the stores of a tree.
pub fn load(input: SessionsLoadInput, context: &CaseContext) -> Outcome<SessionsLoadResult> {
    let (_, options) = home_of(context, &input.tree, false)?;
    let options = SessionOptions {
        windows: input.windows,
        ..options
    };
    let made = block_on(session_load(input.cli, input.id, options))?;
    Ok(match made {
        Ok(load) => SessionsLoadResult {
            load: Some(load),
            refused: None,
        },
        Err(refused) => SessionsLoadResult {
            load: None,
            refused: Some(*refused),
        },
    })
}

pub fn open(input: SessionsOpenInput) -> Outcome<SessionsOpenResult> {
    let sessions = cli_sessions(input.cli);
    let session = OpenTarget {
        id: &input.id,
        folder: &input.folder,
        model: input.model.as_deref(),
    };
    let program = format!("/bin/{}", sessions.command());
    Ok(SessionsOpenResult {
        open: sessions.open(&session, &program),
    })
}
