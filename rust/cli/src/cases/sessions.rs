//! Session store cases.

use std::fs::File;
use std::path::Path;
use std::time::UNIX_EPOCH;

use nyaaai_contract::id::CountedIds;
use nyaaai_contract::json::parse_json;
use nyaaai_contract::shapes::sessions::{CliName, SessionInfo};
use nyaaai_contract::time::SteppedClock;
use nyaaai_operator::cli_run::Env;
use nyaaai_operator::cli_sessions::{Failure, MoveTarget, OpenTarget, SessionContext};
use nyaaai_operator::opencode::compact::{
    OpenCodeCompactPorts, open_code_clone, open_code_compacted, open_code_cut,
};
use nyaaai_operator::session_load::{
    NO_LOAD, claude_row_load, copilot_row_load, load_of as estimate_of, open_code_load,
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
