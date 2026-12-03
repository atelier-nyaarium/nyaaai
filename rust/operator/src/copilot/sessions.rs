//! GitHub Copilot CLI's session store.

use std::fs;
use std::path::{Path, PathBuf};

use nyaaai_contract::id::RandomIds;
use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionRead, SessionRefusal,
};
use nyaaai_contract::text::trim_text;
use nyaaai_contract::time::SystemClock;

use super::handoff::handoff_of_copilot;
use super::seed::{COPILOT_SEED_VERSIONS, CopilotSeedOptions, copilot_seed};
use crate::claude::session_row::is_file_name;
use crate::cli_run::unless_cancelled;
use crate::cli_sessions::{
    CliSessions, Failure, OpenTarget, Run, SessionAt, SessionContext, WriteTarget, file_time,
    named_file, names_in, printed_by, read_as, refusal, resumed, seen_lines, unknown_session,
};
use crate::handoff_reader::{HandoffOptions, text_at};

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

fn info_of(id: &str, context: &SessionContext) -> Option<SessionInfo> {
    if !is_file_name(id) {
        return None;
    }
    let updated_at = file_time(&events_of(id, context))?;
    let workspace = store_of(context).join(id).join("workspace.yaml");
    let workspace = fs::read_to_string(workspace).unwrap_or_default();
    Some(SessionInfo {
        cli: CliName::Copilot,
        id: id.to_owned(),
        folder: yaml_text(&workspace, "cwd"),
        title: yaml_text(&workspace, "name"),
        updated_at,
    })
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
                secrets: &context.secrets,
                max_bytes: None,
            },
        )?;
        read_as(made, newest)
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
}
