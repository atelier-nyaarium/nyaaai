//! The sessions of the agent CLIs on this machine.

use std::fs;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::order::compare_text;
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::sessions::{
    CliName, InstalledCli, ModelWindow, SessionInfo, SessionLoad, SessionMessage, SessionRead,
    SessionRefusal, SessionRefused, SessionWritten,
};
use nyaaai_process::threads::on_thread;

pub use crate::claude::sessions::CompactTarget;
use crate::claude::sessions::{ClaudeSessions, claude_messages, compact_claude};
use crate::cli_run::Env;
pub use crate::cli_sessions::SessionAt;
use crate::cli_sessions::{
    CliSessions, CompactSessionTarget, Failure, MoveTarget, OpenTarget, SessionContext,
    WriteTarget, installed_cli, needed_cli, refusal,
};
use crate::codex::sessions::CodexSessions;
use crate::copilot::sessions::CopilotSessions;
use crate::opencode::sessions::OpenCodeSessions;
use crate::session_load::{is_loaded, keep_bytes_of, load_of};

#[derive(Clone, Default)]
pub struct SessionOptions {
    /// The person's own when absent.
    pub home: Option<String>,
    /// This process's own when absent.
    pub env: Option<Env>,
    /// In place of those on PATH.
    pub programs: Vec<(CliName, String)>,
    pub cancel: Option<CancelToken>,
    /// For each run of a CLI.
    pub timeout_ms: Option<u64>,
    /// Scrubbed from what is read.
    pub secrets: Vec<String>,
    /// The host's windows, ahead of a CLI's own.
    pub windows: Vec<ModelWindow>,
}

#[derive(Debug, Clone)]
pub struct SessionSource {
    pub cli: CliName,
    pub at: SessionAt,
}

#[derive(Debug, Clone)]
pub struct SessionTarget {
    pub cli: CliName,
    pub folder: String,
    /// `provider/model` for OpenCode.
    pub model: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ConvertTarget {
    pub cli: CliName,
    /// Where the session ran when absent.
    pub folder: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SessionsWhere {
    pub cli: Option<CliName>,
    pub folder: Option<String>,
}

pub type SessionAnswer<T> = Result<T, Box<SessionRefused>>;

pub fn cli_sessions(cli: CliName) -> &'static dyn CliSessions {
    match cli {
        CliName::Claude => &ClaudeSessions,
        CliName::Opencode => &OpenCodeSessions,
        CliName::Copilot => &CopilotSessions,
        CliName::Codex => &CodexSessions,
    }
}

fn context_of(options: SessionOptions) -> SessionContext {
    let own = || {
        std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect()
    };
    let mut env = options.env.unwrap_or_else(own);
    let home = options
        .home
        .or_else(|| env.get("HOME").cloned())
        .or_else(|| std::env::home_dir().map(|home| home.to_string_lossy().into_owned()))
        .unwrap_or_default();
    env.insert("HOME".to_owned(), home.clone());
    SessionContext {
        home,
        env,
        programs: options.programs,
        timeout_ms: options.timeout_ms,
        cancel: options.cancel,
        secrets: options.secrets,
    }
}

fn refused_by(failure: Failure, context: &SessionContext) -> Box<SessionRefused> {
    let error = match failure {
        Failure::Refused(refused) => return refused,
        Failure::Io(error) => error,
    };
    let cancelled = context
        .cancel
        .as_ref()
        .is_some_and(CancelToken::is_cancelled);
    let (reason, detail) = if cancelled {
        (SessionRefusal::Cancelled, "It was cancelled.".to_owned())
    } else {
        (SessionRefusal::Failed, error.to_string())
    };
    Box::new(SessionRefused {
        reason,
        detail,
        cut: None,
        handoff: None,
    })
}

async fn answered<T: Send + 'static>(
    options: SessionOptions,
    run: impl FnOnce(&SessionContext) -> Result<T, Failure> + Send + 'static,
) -> SessionAnswer<T> {
    let work = move || {
        let context = context_of(options);
        run(&context).map_err(|failure| refused_by(failure, &context))
    };
    on_thread(work).await.unwrap_or_else(|error| {
        Err(Box::new(SessionRefused {
            reason: SessionRefusal::Failed,
            detail: error.to_string(),
            cut: None,
            handoff: None,
        }))
    })
}

fn claude_only(cli: CliName) -> Result<(), Failure> {
    if cli == CliName::Claude {
        return Ok(());
    }
    let name = cli_sessions(cli).name();
    Err(refusal(
        SessionRefusal::NotSupported,
        format!("{name} has no such call."),
    ))
}

/// The installed CLI, on a version the act is proven on.
fn proven(
    sessions: &dyn CliSessions,
    act: &str,
    context: &SessionContext,
) -> Result<InstalledCli, Failure> {
    let found = needed_cli(sessions, context)?;
    let on = if act == "move" {
        sessions.moved_versions()
    } else {
        sessions.compacted_versions()
    };
    let proven = found
        .version
        .as_deref()
        .is_some_and(|version| on.contains(&version));
    if !proven {
        let versions = on.join(", ");
        let held = found.version.as_deref().unwrap_or("of an unknown version");
        return Err(refusal(
            SessionRefusal::UnprovenVersion,
            format!(
                "A {act} is not proven on {} {held}; {versions} is.",
                sessions.name()
            ),
        ));
    }
    Ok(found)
}

fn resolved(folder: &str) -> Option<String> {
    let held = fs::canonicalize(folder).ok()?;
    Some(held.to_string_lossy().into_owned())
}

/// Those that answer their version.
pub async fn installed_clis(options: SessionOptions) -> Vec<InstalledCli> {
    let found = answered(options, |context| {
        let asked = CliName::ALL.into_iter().map(cli_sessions);
        Ok(asked
            .filter_map(|sessions| installed_cli(sessions, context).ok().flatten())
            .collect())
    });
    found.await.unwrap_or_default()
}

/// Newest first; a CLI that cannot answer lists none.
pub async fn list_sessions(within: SessionsWhere, options: SessionOptions) -> Vec<SessionInfo> {
    let found = answered(options, move |context| {
        let folder = within
            .folder
            .map(|folder| resolved(&folder).unwrap_or(folder));
        let mut infos: Vec<SessionInfo> = CliName::ALL
            .into_iter()
            .filter(|cli| within.cli.is_none_or(|asked| asked == *cli))
            .filter_map(|cli| cli_sessions(cli).list(folder.as_deref(), context).ok())
            .flatten()
            .collect();
        infos.sort_by(|a, b| {
            let newest = b.updated_at.cmp(&a.updated_at);
            newest.then_with(|| compare_text(&a.id, &b.id))
        });
        Ok(infos)
    });
    found.await.unwrap_or_default()
}

pub async fn find_session(cli: CliName, id: &str, options: SessionOptions) -> Option<SessionInfo> {
    let id = id.to_owned();
    let found = answered(options, move |context| cli_sessions(cli).find(&id, context));
    found.await.ok().flatten()
}

pub async fn read_session(
    source: SessionSource,
    options: SessionOptions,
) -> SessionAnswer<SessionRead> {
    let read = move |context: &SessionContext| cli_sessions(source.cli).read(&source.at, context);
    answered(options, read).await
}

fn written(
    handoff: &Handoff,
    target: &SessionTarget,
    context: &SessionContext,
) -> Result<SessionWritten, Failure> {
    let sessions = cli_sessions(target.cli);
    let found = needed_cli(sessions, context)?;
    if !found.proven {
        let version = found.version.as_deref().unwrap_or("of an unknown version");
        let versions = sessions.proven_versions().join(", ");
        return Err(refusal(
            SessionRefusal::UnprovenVersion,
            format!(
                "{} {version} is not proven; {versions} is.",
                sessions.name()
            ),
        ));
    }
    let Some(folder) = resolved(&target.folder).filter(|folder| fs::read_dir(folder).is_ok())
    else {
        return Err(refusal(
            SessionRefusal::NotFound,
            format!("There is no folder {}.", target.folder),
        ));
    };
    let model = target.model.as_deref();
    let place = WriteTarget {
        program: &found.program,
        folder: &folder,
        model,
    };
    let id = sessions.write(handoff, &place, context)?;
    let opened = OpenTarget {
        id: &id,
        folder: &folder,
        model,
    };
    Ok(SessionWritten {
        cli: target.cli,
        open: sessions.open(&opened, &found.program),
        folder: folder.clone(),
        id,
    })
}

/// Only for a version it is proven on.
pub async fn write_session(
    handoff: Handoff,
    target: SessionTarget,
    options: SessionOptions,
) -> SessionAnswer<SessionWritten> {
    answered(options, move |context| written(&handoff, &target, context)).await
}

/// Stays in its folder unless the target names one. A refusal to write carries the handoff.
pub async fn convert_session(
    source: SessionSource,
    target: ConvertTarget,
    options: SessionOptions,
) -> SessionAnswer<SessionWritten> {
    let read = read_session(source, options.clone()).await?;
    let handoff = read.handoff;
    let Some(folder) = target.folder.or(read.folder) else {
        return Err(Box::new(SessionRefused {
            reason: SessionRefusal::NoKnownPlace,
            detail: "The session names no folder.".to_owned(),
            cut: None,
            handoff: Some(handoff),
        }));
    };
    let target = SessionTarget {
        cli: target.cli,
        folder,
        model: target.model,
    };
    let written = write_session(handoff.clone(), target, options).await;
    written.map_err(|mut refused| {
        refused.handoff = Some(handoff);
        refused
    })
}

/// A session in another folder, whole and under its id; the caller closes it first. Only for a version a move is
/// proven on.
pub async fn move_session(
    cli: CliName,
    id: String,
    folder: String,
    options: SessionOptions,
) -> SessionAnswer<SessionWritten> {
    let sessions = cli_sessions(cli);
    answered(options, move |context| {
        let found = proven(sessions, "move", context)?;
        let Some(to) = resolved(&folder).filter(|folder| fs::read_dir(folder).is_ok()) else {
            return Err(refusal(
                SessionRefusal::NotFound,
                format!("There is no folder {folder}."),
            ));
        };
        let target = MoveTarget {
            id: &id,
            folder: &to,
            program: &found.program,
        };
        sessions.move_to(&target, context)?;
        let opened = OpenTarget {
            id: &id,
            folder: &to,
            model: None,
        };
        Ok(SessionWritten {
            cli,
            open: sessions.open(&opened, &found.program),
            folder: to.clone(),
            id: id.clone(),
        })
    })
    .await
}

/// The person's, since the last compaction; newest first.
pub async fn session_messages(
    cli: CliName,
    id: &str,
    options: SessionOptions,
) -> SessionAnswer<Vec<SessionMessage>> {
    let id = id.to_owned();
    let said = move |context: &SessionContext| {
        claude_only(cli)?;
        claude_messages(&id, context)
    };
    answered(options, said).await
}

/// What a session's last request put in its model's window. An estimate where its CLI recorded no count.
pub async fn session_load(
    cli: CliName,
    id: String,
    options: SessionOptions,
) -> SessionAnswer<SessionLoad> {
    let windows = options.windows.clone();
    answered(options, move |context| {
        let held = cli_sessions(cli).load(&id, context)?;
        let load = load_of(&held, &windows);
        Ok(SessionLoad {
            cli,
            id: id.clone(),
            tokens: load.tokens,
            counted: load.counted,
            window: load.window,
            window_from: load.window_from,
            model: load.model,
        })
    })
    .await
}

/// A closed session compacted: a summary stands for what is above the newest turns that fit a tenth of its window.
/// The caller stops it between turns first. OpenCode's and Copilot's keep their id. Claude Code's and Codex's are
/// a new session, and the old one stays. Only for a version the compaction is proven on.
pub async fn compact_session(
    cli: CliName,
    id: String,
    options: SessionOptions,
) -> SessionAnswer<SessionWritten> {
    let windows = options.windows.clone();
    answered(options, move |context| {
        let sessions = cli_sessions(cli);
        let found = proven(sessions, "compaction", context)?;
        let held = sessions.load(&id, context)?;
        let load = load_of(&held, &windows);
        let target = CompactSessionTarget {
            id: &id,
            program: &found.program,
            keep_bytes: u64::try_from(keep_bytes_of(load.window)).unwrap_or(0),
        };
        let now = sessions.compact(&target, context)?;
        let folder = sessions
            .find(&now, context)?
            .and_then(|held| held.folder)
            .unwrap_or_else(|| context.home.clone());
        let opened = OpenTarget {
            id: &now,
            folder: &folder,
            model: None,
        };
        Ok(SessionWritten {
            cli,
            open: sessions.open(&opened, &found.program),
            folder,
            id: now,
        })
    })
    .await
}

/// `compactSession` for a session at four fifths of its window. Undefined below that: nothing was done.
pub async fn compact_if_loaded(
    cli: CliName,
    id: String,
    options: SessionOptions,
) -> SessionAnswer<Option<SessionWritten>> {
    let load = session_load(cli, id.clone(), options.clone()).await?;
    if !is_loaded(load.tokens, load.window) {
        return Ok(None);
    }
    compact_session(cli, id, options).await.map(Some)
}

/// Claude Code only. The caller stops the session between turns first; its file stays.
pub async fn compact_above(
    target: CompactTarget,
    options: SessionOptions,
) -> SessionAnswer<SessionWritten> {
    answered(options, move |context| compact_claude(&target, context)).await
}
