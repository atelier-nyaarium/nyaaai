//! Session store cases.

use nyaaai_contract::shapes::sessions::SessionInfo;
use nyaaai_operator::cli_run::Env;
use nyaaai_operator::cli_sessions::OpenTarget;
use nyaaai_operator::sessions::{
    SessionAt, SessionOptions, SessionSource, SessionsWhere, cli_sessions, list_sessions,
    read_session, session_messages,
};
use nyaaai_testkit::cases::{CaseContext, Outcome, block_on, failed};
use nyaaai_testkit::tree::plant;
use nyaaai_testkit::tree_shapes::TreeEntry;

use super::shapes::*;

/// A home where no CLI is installed.
fn home_of(
    context: &CaseContext,
    tree: &[TreeEntry],
    elsewhere: bool,
) -> Outcome<(String, SessionOptions)> {
    let root = context.tmp()?;
    plant(root, tree).map_err(failed)?;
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
    for info in &mut sessions {
        info.updated_at = 0;
    }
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
