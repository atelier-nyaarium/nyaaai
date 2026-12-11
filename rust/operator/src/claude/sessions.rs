//! Claude Code's session store.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::future::Future;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::thread;

use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::order::compare_text;
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::session_cut::{CutMode, CutRequest};
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionMessage, SessionRead, SessionRefusal, SessionWritten,
    StoreLoad,
};
use nyaaai_contract::text::head_of;
use nyaaai_contract::time::{Clock, SystemClock};

use super::compact_run::{CompactRunOptions, compact_blocking};
use super::handoff::{ClaudeHandoffOptions, handoff_of_claude, person_text};
use super::seed::{CLAUDE_SEED_VERSIONS, ClaudeSeedOptions, claude_seed, claude_session_place};
use super::session_cut::{
    CutError, CutPorts, Lines, cut_session, index_session, pick_by_size, refoldered, request_for,
};
use super::session_file::{FileCutPorts, lines_of, session_lines_by, write_lines};
use super::session_row::{is_file_name, parse_row, text_of_key};
use super::session_summary::{BuiltPorts, ClonePorts, CompactFuture, summarize_above};
use crate::cli_run::{private_folder, unless_cancelled, write_private};
use crate::cli_sessions::{
    CliSessions, CompactSessionTarget, Failure, MoveTarget, OpenTarget, SessionAt, SessionContext,
    WriteTarget, cannot_compact, file_time, held_lines, named_file, names_in, needed_cli, read_as,
    refusal, resumed, seen_lines, too_short, unknown_session,
};
use crate::handoff_reader::row_of;
use crate::session_load::{NO_LOAD, claude_row_load};

const ROWS: &str = ".jsonl";
/// Ends the name a moved file is written under; no listing takes it for a session.
const MOVING: &str = ".moving";
/// Subagent transcripts of older versions.
const SUBAGENT: &str = "agent-";
const HEAD_BYTES: usize = 1 << 14;
/// The CLI keeps the title near the end.
const TAIL_BYTES: u64 = 1 << 16;
const START_CHARS: usize = 200;

#[derive(Debug, Clone)]
pub struct CompactTarget {
    pub id: String,
    pub message_id: String,
    /// Writes the summary.
    pub model: Option<String>,
}

struct HeldFile {
    file: PathBuf,
    updated_at: i64,
}

fn projects_of(context: &SessionContext) -> PathBuf {
    let named = context.env.get("CLAUDE_CONFIG_DIR");
    named
        .map_or_else(|| Path::new(&context.home).join(".claude"), PathBuf::from)
        .join("projects")
}

fn is_there(at: &Path) -> bool {
    fs::symlink_metadata(at).is_ok()
}

fn refoldered_lines<'a>(
    lines: impl Iterator<Item = io::Result<String>> + 'a,
    folder: &'a str,
    named: &'a Cell<usize>,
) -> impl Iterator<Item = io::Result<String>> + 'a {
    lines.map(move |line| {
        line.map(|line| {
            if parse_row(&line).is_some_and(|row| text_of_key(&row, "cwd").is_some()) {
                named.set(named.get() + 1);
            }
            refoldered(&line, folder)
        })
    })
}

/// A moved file, under the mode it had.
fn moving_file(file: &Path, held: &fs::Metadata) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(held.permissions().mode() & 0o777);
    }
    #[cfg(not(unix))]
    {
        let _ = held;
    }
    options.open(file)
}

fn timed(file: PathBuf) -> Option<HeldFile> {
    let updated_at = file_time(&file)?;
    Some(HeldFile { file, updated_at })
}

/// The greater path breaks a tie.
fn oldest_first(a: &HeldFile, b: &HeldFile) -> Ordering {
    let times = a.updated_at.cmp(&b.updated_at);
    times.then_with(|| compare_text(&a.file.to_string_lossy(), &b.file.to_string_lossy()))
}

/// A session continued elsewhere has two files.
fn newest_of(id: &str, context: &SessionContext) -> Option<HeldFile> {
    if !is_file_name(id) {
        return None;
    }
    let projects = projects_of(context);
    names_in(&projects)
        .into_iter()
        .filter_map(|project| timed(projects.join(project).join(format!("{id}{ROWS}"))))
        .max_by(oldest_first)
}

fn file_of(id: &str, context: &SessionContext) -> Result<PathBuf, Failure> {
    newest_of(id, context)
        .map(|held| held.file)
        .ok_or_else(|| unknown_session(&ClaudeSessions, id))
}

/// A session continued elsewhere names both folders; its file stands in one's place.
fn folder_of(file: &Path) -> io::Result<Option<String>> {
    let project = file.parent().and_then(Path::file_name);
    let mut began: Option<String> = None;
    for line in session_lines_by(file, HEAD_BYTES)? {
        let row = parse_row(&line?);
        let Some(folder) = row.as_ref().and_then(|row| text_of_key(row, "cwd")) else {
            continue;
        };
        let place = claude_session_place(folder, "any");
        let Some((named, _)) = place.as_deref().and_then(|place| place.split_once('/')) else {
            return Ok(Some(folder.to_owned()));
        };
        if project.is_some_and(|project| project == named) {
            return Ok(Some(folder.to_owned()));
        }
        began.get_or_insert_with(|| folder.to_owned());
    }
    Ok(began)
}

fn title_of(file: &Path) -> io::Result<Option<String>> {
    let mut held = File::open(file)?;
    let size = held.seek(SeekFrom::End(0))?;
    held.seek(SeekFrom::Start(size.saturating_sub(TAIL_BYTES)))?;
    let mut bytes = Vec::new();
    held.take(TAIL_BYTES).read_to_end(&mut bytes)?;
    let (mut custom, mut made) = (None, None);
    for line in lines_of(&bytes) {
        if !line.contains("-title\"") {
            continue;
        }
        let Some(row) = parse_row(&line) else {
            continue;
        };
        let text = |key| text_of_key(&row, key).unwrap_or("").to_owned();
        match text_of_key(&row, "type") {
            Some("custom-title") => custom = Some(text("customTitle")),
            Some("ai-title") => made = Some(text("aiTitle")),
            _ => {}
        }
    }
    let said = |text: &String| !text.is_empty();
    Ok(custom.filter(said).or(made.filter(said)))
}

fn info_of(held: &HeldFile) -> Result<SessionInfo, Failure> {
    let id = held.file.file_stem().unwrap_or_default();
    Ok(SessionInfo {
        cli: CliName::Claude,
        id: id.to_string_lossy().into_owned(),
        folder: folder_of(&held.file)?,
        title: title_of(&held.file)?,
        updated_at: held.updated_at,
    })
}

pub struct ClaudeSessions;

impl CliSessions for ClaudeSessions {
    fn cli(&self) -> CliName {
        CliName::Claude
    }

    fn name(&self) -> &'static str {
        "Claude Code"
    }

    fn command(&self) -> &'static str {
        "claude"
    }

    fn proven_versions(&self) -> &'static [&'static str] {
        CLAUDE_SEED_VERSIONS
    }

    fn list(
        &self,
        folder: Option<&str>,
        context: &SessionContext,
    ) -> Result<Vec<SessionInfo>, Failure> {
        let projects = projects_of(context);
        let place = folder.and_then(|folder| claude_session_place(folder, "any"));
        let named = match place.as_deref().and_then(|place| place.split_once('/')) {
            Some((project, _)) => vec![project.to_owned()],
            None => names_in(&projects),
        };
        let mut newest: BTreeMap<String, HeldFile> = BTreeMap::new();
        for project in named {
            let project = projects.join(project);
            for name in names_in(&project) {
                if !name.ends_with(ROWS) || name.starts_with(SUBAGENT) {
                    continue;
                }
                let Some(held) = timed(project.join(&name)) else {
                    continue;
                };
                let known = newest.get(&name);
                if known.is_none_or(|known| oldest_first(&held, known).is_gt()) {
                    newest.insert(name, held);
                }
            }
        }
        let mut infos = Vec::new();
        for held in newest.values() {
            unless_cancelled(context.cancel.as_ref())?;
            // It may be gone by now.
            let Ok(info) = info_of(held) else {
                continue;
            };
            if folder.is_none() || info.folder.as_deref() == folder {
                infos.push(info);
            }
        }
        Ok(infos)
    }

    fn find(&self, id: &str, context: &SessionContext) -> Result<Option<SessionInfo>, Failure> {
        newest_of(id, context)
            .map(|held| info_of(&held))
            .transpose()
    }

    fn read(&self, source: &SessionAt, context: &SessionContext) -> Result<SessionRead, Failure> {
        let file = match source {
            SessionAt::File(file) => named_file(file)?.to_owned(),
            SessionAt::Id(id) => file_of(id, context)?,
        };
        let made = handoff_of_claude(
            held_lines(&file, context)?,
            &ClaudeHandoffOptions {
                path: &file.to_string_lossy(),
                body_of: None,
                max_bytes: None,
            },
        )?;
        read_as(made, folder_of(&file)?)
    }

    fn write(
        &self,
        handoff: &Handoff,
        target: &WriteTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let folder = target.folder;
        let seed = claude_seed(
            handoff,
            &ClaudeSeedOptions {
                ids: &RandomIds,
                clock: &SystemClock,
                folder,
            },
        );
        let Some(place) = claude_session_place(folder, &seed.session_id) else {
            return Err(refusal(
                SessionRefusal::NoKnownPlace,
                format!("Claude Code has no known place for {folder}."),
            ));
        };
        let file = projects_of(context).join(place);
        if let Some(parent) = file.parent() {
            private_folder(parent, true)?;
        }
        write_private(&file, &seed.text, context.cancel.as_ref())?;
        Ok(seed.session_id)
    }

    fn open(&self, session: &OpenTarget<'_>, program: &str) -> Command {
        resumed(session, program)
    }

    fn move_to(&self, session: &MoveTarget<'_>, context: &SessionContext) -> Result<(), Failure> {
        let from = file_of(session.id, context)?;
        let folder = session.folder;
        let Some(place) = claude_session_place(folder, session.id) else {
            return Err(refusal(
                SessionRefusal::NoKnownPlace,
                format!("Claude Code has no known place for {folder}."),
            ));
        };
        let to = projects_of(context).join(place);
        let from_text = from.to_string_lossy().into_owned();
        let to_text = to.to_string_lossy().into_owned();
        let beside = PathBuf::from(from_text.strip_suffix(ROWS).unwrap_or(&from_text));
        let beside_to = PathBuf::from(to_text.strip_suffix(ROWS).unwrap_or(&to_text));
        // What the session's agents wrote is in a folder beside its file.
        let carried = to != from && fs::metadata(&beside).is_ok_and(|held| held.is_dir());
        if to != from && (is_there(&to) || (carried && is_there(&beside_to))) {
            return Err(refusal(
                SessionRefusal::Failed,
                format!("{folder} already holds session {}.", session.id),
            ));
        }
        let held = fs::metadata(&from)?;
        let mut name = to.as_os_str().to_owned();
        name.push(MOVING);
        let temp = PathBuf::from(name);
        if let Some(parent) = to.parent() {
            private_folder(parent, true)?;
        }
        let mut file = moving_file(&temp, &held)?;
        let named = Cell::new(0usize);
        let written = seen_lines(&from, context, |_| {})
            .and_then(|lines| write_lines(&mut file, refoldered_lines(lines, folder, &named)));
        if let Err(error) = written {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        if named.get() == 0 {
            drop(file);
            let _ = fs::remove_file(&temp);
            return Err(refusal(
                SessionRefusal::Damaged,
                format!(
                    "Claude Code's session {} names no folder to change.",
                    session.id
                ),
            ));
        }
        // A list orders by it.
        let written = {
            let times = FileTimes::new()
                .set_accessed(held.accessed()?)
                .set_modified(held.modified()?);
            file.set_times(times)
        };
        drop(file);
        if let Err(error) = written.and_then(|()| fs::rename(&temp, &to)) {
            let _ = fs::remove_file(&temp);
            return Err(error.into());
        }
        if to == from {
            return Ok(());
        }
        if carried {
            fs::rename(&beside, &beside_to)?;
        }
        fs::remove_file(&from)?;
        Ok(())
    }

    /// Its own `/compact` writes the summary. The cut is a new session, and the old file stays.
    fn compact(
        &self,
        session: &CompactSessionTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let file = file_of(session.id, context)?;
        let index = index_session(held_lines(&file, context)?)?;
        let Some(message_id) = pick_by_size(&index, session.keep_bytes) else {
            return Err(too_short(session.id));
        };
        // The summary is the session's own model's, not the CLI's default.
        let model = self.load(session.id, context)?.model;
        let target = CompactTarget {
            id: session.id.to_owned(),
            message_id,
            model,
        };
        Ok(compact_claude(&target, context)?.id)
    }

    fn load(&self, id: &str, context: &SessionContext) -> Result<StoreLoad, Failure> {
        let file = file_of(id, context)?;
        let mut held = NO_LOAD;
        for line in held_lines(&file, context)? {
            held = claude_row_load(held, &line?);
        }
        Ok(held)
    }
}

/// Newest first; since the last compaction.
pub(crate) fn claude_messages(
    id: &str,
    context: &SessionContext,
) -> Result<Vec<SessionMessage>, Failure> {
    let mut said: HashMap<String, String> = HashMap::new();
    let file = file_of(id, context)?;
    let index = index_session(seen_lines(&file, context, |row| {
        let Some(row) = row_of(row) else { return };
        if let (Some(uuid), Some(text)) = (text_of_key(row, "uuid"), person_text(row)) {
            said.insert(uuid.to_owned(), head_of(&text, START_CHARS).to_owned());
        }
    })?)?;
    let starts = index.tail.into_iter().rev();
    Ok(starts
        .filter(|row| row.delivered && row.open_tools == 0)
        .filter_map(|row| {
            let id = row.uuid?;
            let text = said.get(&id)?.clone();
            let time = row.at;
            Some(SessionMessage { id, text, time })
        })
        .collect())
}

/// File ports whose summary the CLI writes.
struct OwnPorts<'a> {
    files: FileCutPorts,
    run: &'a dyn Fn(&str) -> CompactRunOptions,
}

impl CutPorts for OwnPorts<'_> {
    fn read(&self) -> io::Result<Lines<'_>> {
        self.files.read()
    }

    fn source_path(&self) -> String {
        self.files.source_path()
    }

    fn create(&self, session_id: &str, lines: &[String]) -> io::Result<()> {
        self.files.create(session_id, lines)
    }

    fn read_built(&self, session_id: &str) -> io::Result<Lines<'_>> {
        self.files.read_built(session_id)
    }

    fn discard(&self, session_id: &str) -> io::Result<()> {
        self.files.discard(session_id)
    }

    fn ids(&self) -> &dyn Ids {
        self.files.ids()
    }

    fn clock(&self) -> &dyn Clock {
        self.files.clock()
    }
}

impl BuiltPorts for OwnPorts<'_> {
    fn built_path(&self, session_id: &str) -> String {
        self.files.built_path(session_id)
    }
}

impl ClonePorts for OwnPorts<'_> {
    fn compact<'a>(&'a self, session_id: &'a str) -> CompactFuture<'a> {
        let ran = compact_blocking(&(self.run)(session_id));
        Box::pin(std::future::ready(ran))
    }
}

/// Every port here answers at once.
fn finished<F: Future>(work: F) -> F::Output {
    let mut work = pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = work.as_mut().poll(&mut context) {
            return value;
        }
        thread::yield_now();
    }
}

fn failed(error: CutError) -> Failure {
    match error {
        CutError::Io(error) => Failure::Io(error),
        CutError::ReadBack(_) => refusal(SessionRefusal::Failed, error.to_string()),
    }
}

/// The session's own file stays.
pub(crate) fn compact_claude(
    target: &CompactTarget,
    context: &SessionContext,
) -> Result<SessionWritten, Failure> {
    let source = file_of(&target.id, context)?;
    let Some(folder) = folder_of(&source)? else {
        return Err(refusal(
            SessionRefusal::Damaged,
            format!("The session {} names no folder.", target.id),
        ));
    };
    let found = needed_cli(&ClaudeSessions, context)?;
    let run = |session_id: &str| CompactRunOptions {
        cli: found.program.clone(),
        session_id: session_id.to_owned(),
        cwd: folder.clone(),
        model: target.model.clone(),
        timeout_ms: context.timeout_ms,
        secrets: context.secrets.clone(),
        env: Some(context.env.clone()),
        cancel: context.cancel.clone(),
    };
    let ports = OwnPorts {
        files: FileCutPorts {
            out: source.parent().unwrap_or(Path::new("")).to_owned(),
            source,
            keep_out_of: None,
        },
        run: &run,
    };
    let made = finished(summarize_above(&ports, &target.message_id))
        .map_err(failed)?
        .map_err(cannot_compact)?;
    unless_cancelled(context.cancel.as_ref())?;
    let request = CutRequest {
        target_uuid: Some(target.message_id.clone()),
        summary_text: Some(made.summary_text),
        summary_as_is: Some(true),
        ..request_for(CutMode::Compact)
    };
    let done = finished(cut_session(&ports, &request))
        .map_err(failed)?
        .map_err(cannot_compact)?;
    let opened = OpenTarget {
        id: &done.session_id,
        folder: &folder,
        model: None,
    };
    Ok(SessionWritten {
        cli: CliName::Claude,
        open: resumed(&opened, &found.program),
        folder: folder.clone(),
        id: done.session_id,
    })
}
