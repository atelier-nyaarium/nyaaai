//! What each CLI's sessions answer.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::shapes::handoff::{Handoff, HandoffMade, HandoffRefusal, HandoffRefused};
use nyaaai_contract::shapes::session_cut::{CutRefusal, CutRefused};
use nyaaai_contract::shapes::sessions::{
    CliName, Command, InstalledCli, SessionInfo, SessionRead, SessionRefusal, SessionRefused,
    StoreLoad,
};

use crate::claude::cli_version::version_in;
use crate::claude::session_file::session_lines;
use crate::cli_run::{
    CliRan, CliRunOptions, Env, private_folder, run_cli, unless_cancelled, write_private,
};

const CLI_WAIT_MS: u64 = 120_000;
const KEPT: &str = "nyaaai-kept-";

#[derive(Clone)]
pub struct SessionContext {
    pub home: String,
    pub env: Env,
    pub programs: Vec<(CliName, String)>,
    /// Each CLI run's; its own when absent.
    pub timeout_ms: Option<u64>,
    pub cancel: Option<CancelToken>,
    pub secrets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionAt {
    Id(String),
    /// Holds what the CLI keeps; OpenCode's is an export.
    File(String),
}

pub struct WriteTarget<'a> {
    pub program: &'a str,
    /// It exists.
    pub folder: &'a str,
    pub model: Option<&'a str>,
}

pub struct OpenTarget<'a> {
    pub id: &'a str,
    pub folder: &'a str,
    pub model: Option<&'a str>,
}

pub struct MoveTarget<'a> {
    pub id: &'a str,
    pub folder: &'a str,
    pub program: &'a str,
}

pub struct CompactSessionTarget<'a> {
    pub id: &'a str,
    pub program: &'a str,
    /// The bytes of the newest turns a compaction keeps.
    pub keep_bytes: u64,
}

#[derive(Debug)]
pub enum Failure {
    Refused(Box<SessionRefused>),
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Every call may block.
pub trait CliSessions: Sync {
    fn cli(&self) -> CliName;
    fn name(&self) -> &'static str;
    fn command(&self) -> &'static str;
    /// Below home, after PATH.
    fn own_folder(&self) -> Option<&'static str> {
        None
    }
    fn proven_versions(&self) -> &'static [&'static str];
    /// In any order.
    fn list(
        &self,
        folder: Option<&str>,
        context: &SessionContext,
    ) -> Result<Vec<SessionInfo>, Failure>;
    fn find(&self, id: &str, context: &SessionContext) -> Result<Option<SessionInfo>, Failure>;
    fn read(&self, source: &SessionAt, context: &SessionContext) -> Result<SessionRead, Failure>;
    /// Answers the new id.
    fn write(
        &self,
        handoff: &Handoff,
        target: &WriteTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure>;
    fn open(&self, session: &OpenTarget<'_>, program: &str) -> Command;
    /// The versions a move is proven on.
    fn moved_versions(&self) -> &'static [&'static str];
    /// Moves a closed session to another folder, whole and under its id. The folder exists.
    fn move_to(&self, session: &MoveTarget<'_>, context: &SessionContext) -> Result<(), Failure>;
    /// Compacts a closed session: a summary stands for what is above the newest turns that fit `keep_bytes`.
    /// Answers the id it then has.
    fn compact(
        &self,
        session: &CompactSessionTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure>;
    /// The versions a compaction is proven on.
    fn compacted_versions(&self) -> &'static [&'static str];
    /// What its own record says of a session's load.
    fn load(&self, id: &str, context: &SessionContext) -> Result<StoreLoad, Failure>;
}

/// Both that resume find a session from its folder.
pub(crate) fn resumed(session: &OpenTarget<'_>, program: &str) -> Command {
    let mut args = vec!["--resume", session.id];
    if let Some(model) = session.model {
        args.extend(["--model", model]);
    }
    Command {
        program: program.to_owned(),
        args: args.into_iter().map(str::to_owned).collect(),
        cwd: session.folder.to_owned(),
    }
}

pub(crate) fn refusal(reason: SessionRefusal, detail: impl Into<String>) -> Failure {
    Failure::Refused(Box::new(SessionRefused {
        reason,
        detail: detail.into(),
        cut: None,
        handoff: None,
    }))
}

pub(crate) fn cannot_compact(refused: CutRefused) -> Failure {
    Failure::Refused(Box::new(SessionRefused {
        reason: SessionRefusal::CannotCompact,
        detail: refused.detail,
        cut: Some(refused.reason),
        handoff: None,
    }))
}

/// A file's time, in whole milliseconds.
pub(crate) fn file_time(file: &Path) -> Option<i64> {
    let held = fs::metadata(file).ok().filter(fs::Metadata::is_file)?;
    let since = held.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// A store may not exist.
pub(crate) fn names_in(folder: &Path) -> Vec<String> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

pub(crate) fn named_file(file: &str) -> Result<&Path, Failure> {
    let held = Path::new(file);
    if file_time(held).is_none() {
        return Err(refusal(
            SessionRefusal::NotFound,
            format!("There is no file {file}."),
        ));
    }
    Ok(held)
}

/// Text nothing else holds any more, in a private file that stays. Answers its path.
pub(crate) fn kept_text(
    name: &str,
    text: &str,
    context: &SessionContext,
) -> Result<String, Failure> {
    let temp = context
        .env
        .get("TMPDIR")
        .or_else(|| context.env.get("TEMP"))
        .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    let folder = temp.join(format!("{KEPT}{}", RandomIds.new_id()));
    private_folder(&folder, false)?;
    let file = folder.join(name);
    write_private(&file, text, None)?;
    Ok(file.to_string_lossy().into_owned())
}

/// The CLI was asked for a summary and answered none.
pub(crate) fn no_summary(sessions: &dyn CliSessions) -> Failure {
    cannot_compact(CutRefused {
        reason: CutRefusal::CompactFailed,
        detail: format!("{} failed to produce a summary.", sessions.name()),
    })
}

/// Everything in the session would be kept.
pub(crate) fn too_short(id: &str) -> Failure {
    cannot_compact(CutRefused {
        reason: CutRefusal::NothingAbove,
        detail: format!("Session {id} is too short to compact."),
    })
}

pub(crate) fn unknown_session(sessions: &dyn CliSessions, id: &str) -> Failure {
    let name = sessions.name();
    refusal(
        SessionRefusal::NotFound,
        format!("{name} has no session {id}."),
    )
}

fn is_program(file: &Path) -> bool {
    let Some(held) = fs::metadata(file).ok().filter(fs::Metadata::is_file) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        held.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = held;
        true
    }
}

pub(crate) fn program_of(sessions: &dyn CliSessions, context: &SessionContext) -> Option<String> {
    let given = context
        .programs
        .iter()
        .find(|(cli, _)| *cli == sessions.cli());
    if let Some((_, program)) = given {
        return Some(program.clone());
    }
    let named = context.env.get("PATH").map_or("", String::as_str);
    let mut folders: Vec<_> = std::env::split_paths(named)
        .filter(|folder| folder.is_absolute())
        .collect();
    let own = sessions.own_folder();
    folders.extend(own.map(|own| Path::new(&context.home).join(own)));
    folders
        .into_iter()
        .map(|folder| folder.join(sessions.command()))
        .find(|file| is_program(file))
        .map(|file| file.to_string_lossy().into_owned())
}

pub(crate) struct Run<'a> {
    pub program: &'a str,
    pub args: &'a dyn Fn(&str) -> Vec<String>,
    /// Home when absent.
    pub cwd: Option<&'a str>,
    pub text: Option<&'a str>,
}

fn run_for(context: &SessionContext, run: &Run<'_>) -> io::Result<CliRan> {
    run_cli(&CliRunOptions {
        program: run.program,
        args: run.args,
        cwd: run.cwd.unwrap_or(&context.home),
        env: Some(&context.env),
        text: run.text,
        input: "",
        timeout_ms: context.timeout_ms.unwrap_or(CLI_WAIT_MS),
        cancel: context.cancel.as_ref(),
    })
}

pub(crate) fn installed_cli(
    sessions: &dyn CliSessions,
    context: &SessionContext,
) -> Result<Option<InstalledCli>, Failure> {
    let Some(program) = program_of(sessions, context) else {
        return Ok(None);
    };
    let run = Run {
        program: &program,
        args: &|_| vec!["--version".to_owned()],
        cwd: None,
        text: None,
    };
    let ran = run_for(context, &run)?;
    if !ran.ok {
        return Ok(None);
    }
    let version = version_in(&ran.out).map(str::to_owned);
    Ok(Some(InstalledCli {
        cli: sessions.cli(),
        program,
        proven: version
            .as_deref()
            .is_some_and(|version| sessions.proven_versions().contains(&version)),
        version,
    }))
}

pub(crate) fn not_installed(sessions: &dyn CliSessions) -> Failure {
    let name = sessions.name();
    refusal(
        SessionRefusal::NotInstalled,
        format!("{name} is not installed."),
    )
}

pub(crate) fn needed_cli(
    sessions: &dyn CliSessions,
    context: &SessionContext,
) -> Result<InstalledCli, Failure> {
    installed_cli(sessions, context)?.ok_or_else(|| not_installed(sessions))
}

/// What a run that must succeed printed.
pub(crate) fn printed_by(
    sessions: &dyn CliSessions,
    context: &SessionContext,
    run: &Run<'_>,
) -> Result<String, Failure> {
    let ran = run_for(context, run)?;
    if !ran.ok {
        let said = ran.said(&context.secrets);
        let name = sessions.name();
        return Err(refusal(
            SessionRefusal::CliRefused,
            format!("{name} refused: {said}"),
        ));
    }
    Ok(ran.out)
}

/// A session file's rows, until cancelled.
pub(crate) fn held_lines<'a>(
    file: &Path,
    context: &'a SessionContext,
) -> io::Result<impl Iterator<Item = io::Result<String>> + 'a> {
    Ok(session_lines(file)?.map(move |line| {
        let line = line?;
        unless_cancelled(context.cancel.as_ref())?;
        Ok(line)
    }))
}

/// Seen as they pass.
pub(crate) fn seen_lines<'a>(
    file: &Path,
    context: &'a SessionContext,
    mut see: impl FnMut(Option<&Value>) + 'a,
) -> io::Result<impl Iterator<Item = io::Result<String>> + 'a> {
    Ok(held_lines(file, context)?.map(move |line| {
        let line = line?;
        see(parse_json(&line).as_ref());
        Ok(line)
    }))
}

pub(crate) fn read_as(
    made: Result<HandoffMade, HandoffRefused>,
    folder: Option<String>,
) -> Result<SessionRead, Failure> {
    let handoff = made
        .map_err(|refused| {
            let reason = match refused.reason {
                HandoffRefusal::UnreadableRows => SessionRefusal::Damaged,
                HandoffRefusal::NoConversation => SessionRefusal::NoConversation,
            };
            refusal(reason, refused.detail)
        })?
        .handoff;
    Ok(SessionRead { handoff, folder })
}
