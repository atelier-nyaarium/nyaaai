//! GitHub Copilot CLI's session store.

use std::fs;
use std::path::{Path, PathBuf};

use nyaaai_contract::id::RandomIds;
use nyaaai_contract::json::{Value, parse_json, quote_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::session_cut::{CutRefusal, CutRefused};
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionRead, SessionRefusal, StoreLoad,
};
use nyaaai_contract::text::{has_control, trim_text};
use nyaaai_contract::time::SystemClock;

use super::compact::{CopilotCompactPorts, copilot_compacted, copilot_cut};
use super::handoff::handoff_of_copilot;
use super::seed::{COPILOT_SEED_VERSIONS, CopilotSeedOptions, copilot_seed};
use crate::claude::session_row::is_file_name;
use crate::cli_run::{replace_file, unless_cancelled};
use crate::cli_sessions::{
    CliSessions, CompactSessionTarget, Failure, MoveTarget, OpenTarget, Run, SessionAt,
    SessionContext, WriteTarget, cannot_compact, file_time, held_lines, named_file, names_in,
    printed_by, read_as, refusal, resumed, seen_lines, unknown_session,
};
use crate::handoff_reader::{HandoffOptions, text_at};
use crate::prompts::{SUMMARY_ASK, summary_stands};
use crate::session_load::{NO_LOAD, copilot_row_load};

/// A whole session was moved on these by hand.
const COPILOT_MOVE_VERSIONS: &[&str] = &["1.0.117", "1.0.124"];

/// A session was compacted on these by hand.
const COPILOT_COMPACT_VERSIONS: &[&str] = &["1.0.124"];

const WORKSPACE: &str = "workspace.yaml";
/// A session's events as its last compaction found them, beside them.
const BEFORE: &str = "events.before-compaction.jsonl";
/// What plain YAML text does not start with.
const YAML_OPENERS: &str = "!&*-?|>'\"%@`{}[],#:";

fn store_of(context: &SessionContext) -> PathBuf {
    let named = context.env.get("COPILOT_HOME");
    named
        .map_or_else(|| Path::new(&context.home).join(".copilot"), PathBuf::from)
        .join("session-state")
}

fn events_of(id: &str, context: &SessionContext) -> PathBuf {
    store_of(context).join(id).join("events.jsonl")
}

fn file_of(id: &str, context: &SessionContext) -> Result<PathBuf, Failure> {
    let file = events_of(id, context);
    if !is_file_name(id) || file_time(&file).is_none() {
        return Err(unknown_session(&CopilotSessions, id));
    }
    Ok(file)
}

/// A top-level text of a YAML map; a block text reads as absent.
fn yaml_text(text: &str, key: &str) -> Option<String> {
    let mut lines = text.split('\n').skip_while(|line| {
        !line
            .strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(':'))
    });
    let first = lines.next()?.get(key.len() + 1..)?;
    let folded: Vec<&str> = std::iter::once(first)
        .chain(lines.take_while(|line| line.starts_with(' ')))
        .map(trim_text)
        .collect();
    let joined = folded.join(" ");
    let value = trim_text(&joined);
    match value.chars().next()? {
        '|' | '>' => None,
        '\'' => {
            let inner = value[1..].strip_suffix('\'').unwrap_or("");
            Some(inner.replace("''", "'"))
        }
        '"' => parse_json(value)?.as_str().map(str::to_owned),
        _ => Some(value.to_owned()),
    }
}

/// Text a YAML map takes as it stands.
fn is_plain_yaml(text: &str) -> bool {
    if text.is_empty() || text != trim_text(text) || has_control(text) {
        return false;
    }
    if text
        .chars()
        .next()
        .is_some_and(|first| YAML_OPENERS.contains(first))
        || text.ends_with(':')
    {
        return false;
    }
    !text.contains(": ") && !text.contains(" #")
}

/// A YAML map with one top-level text set; added at the end when absent.
fn yaml_with(text: &str, key: &str, value: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let line = format!(
        "{key}: {}",
        if is_plain_yaml(value) {
            value.to_owned()
        } else {
            quote_json(value)
        }
    );
    let named = |held: &&str| {
        held.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(':'))
    };
    let Some(at) = lines.iter().position(named) else {
        let end = if text.is_empty() || text.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return format!("{text}{end}{line}\n");
    };
    let below = lines[at + 1..]
        .iter()
        .position(|held| !held.starts_with(' '));
    let end = below.map_or(lines.len(), |below| at + 1 + below);
    let mut kept: Vec<&str> = lines[..at].to_vec();
    kept.push(&line);
    kept.extend_from_slice(&lines[end..]);
    kept.join("\n")
}

fn workspace_of(id: &str, context: &SessionContext) -> PathBuf {
    store_of(context).join(id).join(WORKSPACE)
}

fn info_of(id: &str, context: &SessionContext) -> Option<SessionInfo> {
    if !is_file_name(id) {
        return None;
    }
    let updated_at = file_time(&events_of(id, context))?;
    let workspace = fs::read_to_string(workspace_of(id, context)).unwrap_or_default();
    Some(SessionInfo {
        cli: CliName::Copilot,
        id: id.to_owned(),
        folder: yaml_text(&workspace, "cwd"),
        title: yaml_text(&workspace, "name"),
        updated_at,
    })
}

/// Removes a clone's folder when it goes, however it goes.
struct CloneGuard(PathBuf);

impl Drop for CloneGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The summary a clone of the events gives when asked. The clone's folder is then removed.
fn summarized(
    lines: &[String],
    program: &str,
    file: &Path,
    folder: &str,
    model: Option<&str>,
    context: &SessionContext,
) -> Result<String, Failure> {
    let path = file.to_string_lossy();
    let read = read_as(
        handoff_of_copilot(
            lines.iter().cloned().map(Ok),
            &HandoffOptions {
                path: &path,
                max_bytes: None,
            },
        )?,
        None,
    )?;
    let clone = CopilotSessions.write(
        &read.handoff,
        &WriteTarget {
            program,
            folder,
            model: None,
        },
        context,
    )?;
    let _guard = is_file_name(&clone).then(|| CloneGuard(store_of(context).join(&clone)));
    let mut args: Vec<String> = Vec::new();
    if let Some(model) = model {
        args.push("--model".to_owned());
        args.push(model.to_owned());
    }
    args.push(format!("--session-id={clone}"));
    args.push("-s".to_owned());
    args.push("-p".to_owned());
    args.push(SUMMARY_ASK.to_owned());
    let run = Run {
        program,
        args: &|_| args.clone(),
        cwd: Some(folder),
        text: None,
    };
    let summary = trim_text(&printed_by(&CopilotSessions, context, &run)?).to_owned();
    if summary.is_empty() {
        return Err(cannot_compact(CutRefused {
            reason: CutRefusal::CompactFailed,
            detail: "GitHub Copilot CLI made no summary.".to_owned(),
        }));
    }
    Ok(summary)
}

pub struct CopilotSessions;

impl CliSessions for CopilotSessions {
    fn cli(&self) -> CliName {
        CliName::Copilot
    }

    fn name(&self) -> &'static str {
        "GitHub Copilot CLI"
    }

    fn command(&self) -> &'static str {
        "copilot"
    }

    fn proven_versions(&self) -> &'static [&'static str] {
        COPILOT_SEED_VERSIONS
    }

    fn list(
        &self,
        folder: Option<&str>,
        context: &SessionContext,
    ) -> Result<Vec<SessionInfo>, Failure> {
        let mut infos = Vec::new();
        for id in names_in(&store_of(context)) {
            unless_cancelled(context.cancel.as_ref())?;
            let info = info_of(&id, context);
            infos.extend(info.filter(|info| folder.is_none() || info.folder.as_deref() == folder));
        }
        Ok(infos)
    }

    fn find(&self, id: &str, context: &SessionContext) -> Result<Option<SessionInfo>, Failure> {
        Ok(info_of(id, context))
    }

    fn read(&self, source: &SessionAt, context: &SessionContext) -> Result<SessionRead, Failure> {
        let file = match source {
            SessionAt::File(file) => named_file(file)?.to_owned(),
            SessionAt::Id(id) => file_of(id, context)?,
        };
        let mut newest: Option<String> = None;
        let lines = seen_lines(&file, context, |row| {
            let data = row.and_then(|row| row.get("data"));
            let folder = text_at(data.and_then(|data| data.get("context")), "cwd");
            if let Some(folder) = folder {
                newest = Some(folder.to_owned());
            }
        })?;
        let made = handoff_of_copilot(
            lines,
            &HandoffOptions {
                path: &file.to_string_lossy(),
                max_bytes: None,
            },
        )?;
        // A moved session's events name its old folder until it is resumed.
        let held = match source {
            SessionAt::File(_) => None,
            SessionAt::Id(id) => info_of(id, context).and_then(|info| info.folder),
        };
        read_as(made, held.or(newest))
    }

    fn write(
        &self,
        handoff: &Handoff,
        target: &WriteTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let text = copilot_seed(
            handoff,
            &CopilotSeedOptions {
                ids: &RandomIds,
                clock: &SystemClock,
            },
        );
        let folder = target.folder;
        let args = |held: &str| {
            let options = ["--output", "json", "--working-directory", folder, held];
            let command = ["sessions", "import"].into_iter().chain(options);
            command.map(str::to_owned).collect()
        };
        let run = Run {
            program: target.program,
            args: &args,
            cwd: Some(folder),
            text: Some(&text),
        };
        let printed = parse_json(&printed_by(self, context, &run)?);
        let id = printed
            .as_ref()
            .and_then(|printed| printed.get("sessionId"))
            .and_then(Value::as_str);
        id.map(str::to_owned).ok_or_else(|| {
            refusal(
                SessionRefusal::CliRefused,
                "GitHub Copilot CLI named no session.",
            )
        })
    }

    fn open(&self, session: &OpenTarget<'_>, program: &str) -> Command {
        resumed(session, program)
    }

    fn moved_versions(&self) -> &'static [&'static str] {
        COPILOT_MOVE_VERSIONS
    }

    // The CLI writes the folder into its events and its index when the session is next resumed.
    fn move_to(&self, session: &MoveTarget<'_>, context: &SessionContext) -> Result<(), Failure> {
        file_of(session.id, context)?;
        let file = workspace_of(session.id, context);
        let text = String::from_utf8_lossy(&fs::read(&file).unwrap_or_default()).into_owned();
        replace_file(
            &file,
            &yaml_with(&text, "cwd", session.folder),
            context.cancel.as_ref(),
        )?;
        Ok(())
    }

    fn compacted_versions(&self) -> &'static [&'static str] {
        COPILOT_COMPACT_VERSIONS
    }

    // The session's last model summarizes it. The events before stay beside the events.
    fn compact(
        &self,
        session: &CompactSessionTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let file = file_of(session.id, context)?;
        let mut lines: Vec<String> = Vec::new();
        for line in held_lines(&file, context)? {
            lines.push(line?);
        }
        let Some(cut) = copilot_cut(&lines, session.keep_bytes) else {
            return Err(cannot_compact(CutRefused {
                reason: CutRefusal::NothingAbove,
                detail: format!(
                    "Session {} holds nothing to compact above what it keeps.",
                    session.id
                ),
            }));
        };
        let folder = info_of(session.id, context)
            .and_then(|info| info.folder)
            .unwrap_or_else(|| context.home.clone());
        let held = lines
            .iter()
            .fold(NO_LOAD, |held, line| copilot_row_load(held, line));
        let model = held.model;
        let above = lines[..cut.keep].to_vec();
        let summary = summarized(
            &above,
            session.program,
            &file,
            &folder,
            model.as_deref(),
            context,
        )?;
        let made = copilot_compacted(
            &lines,
            &cut,
            &summary_stands(&summary),
            &CopilotCompactPorts {
                ids: &RandomIds,
                clock: &SystemClock,
            },
        );
        fs::copy(&file, file.parent().unwrap_or(Path::new("")).join(BEFORE))?;
        let text: String = made.iter().map(|line| format!("{line}\n")).collect();
        replace_file(&file, &text, context.cancel.as_ref())?;
        Ok(session.id.to_owned())
    }

    fn load(&self, id: &str, context: &SessionContext) -> Result<StoreLoad, Failure> {
        let file = file_of(id, context)?;
        let mut held = NO_LOAD;
        for line in held_lines(&file, context)? {
            held = copilot_row_load(held, &line?);
        }
        Ok(held)
    }
}
