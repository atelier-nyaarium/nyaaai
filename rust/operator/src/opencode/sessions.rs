//! OpenCode's sessions, through its CLI.

use std::fs;

use nyaaai_contract::id::RandomIds;
use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionRead, SessionRefusal,
};
use nyaaai_contract::text::encode_path_segment;
use nyaaai_contract::time::SystemClock;

use super::handoff::handoff_of_open_code;
use super::seed::{OPENCODE_SEED_VERSIONS, OpenCodeModel, OpenCodeSeedOptions, open_code_seed};
use crate::cli_sessions::{
    CliSessions, Failure, OpenTarget, Run, SessionAt, SessionContext, WriteTarget, named_file,
    not_installed, printed_by, program_of, read_as, refusal, unknown_session,
};
use crate::handoff_reader::{HandoffOptions, text_at};

/// Its own default is 50.
const ALL: &str = "limit=100000&order=desc&parentID=null&archived=false";

fn model_of(text: &str) -> Result<OpenCodeModel, Failure> {
    match text.split_once('/') {
        Some((provider, id)) if !provider.is_empty() && !id.is_empty() => Ok(OpenCodeModel {
            provider_id: provider.to_owned(),
            id: id.to_owned(),
        }),
        _ => Err(refusal(
            SessionRefusal::BadModel,
            "OpenCode takes a model as provider/model.",
        )),
    }
}

fn folder_of(info: Option<&Value>) -> Option<String> {
    let location = info.and_then(|info| info.get("location"));
    text_at(location, "directory").map(str::to_owned)
}

fn info_of(row: &Value) -> Option<SessionInfo> {
    let updated = row.get("time")?.get("updated")?.as_f64()?;
    Some(SessionInfo {
        cli: CliName::Opencode,
        id: text_at(Some(row), "id")?.to_owned(),
        folder: folder_of(Some(row)),
        title: text_at(Some(row), "title").map(str::to_owned),
        updated_at: updated.floor() as i64,
    })
}

fn asked(program: &str, request: &str, context: &SessionContext) -> Result<Option<Value>, Failure> {
    let run = Run {
        program,
        args: &|_| ["api", "get", request].map(str::to_owned).to_vec(),
        cwd: None,
        text: None,
    };
    let printed = parse_json(&printed_by(&OpenCodeSessions, context, &run)?);
    Ok(printed.and_then(|printed| printed.get("data").cloned()))
}

fn exported(id: &str, context: &SessionContext) -> Result<String, Failure> {
    let program =
        program_of(&OpenCodeSessions, context).ok_or_else(|| not_installed(&OpenCodeSessions))?;
    // An id is no option.
    if id.starts_with('-') {
        return Err(unknown_session(&OpenCodeSessions, id));
    }
    let run = Run {
        program: &program,
        args: &|_| ["session", "export", id].map(str::to_owned).to_vec(),
        cwd: None,
        text: None,
    };
    match printed_by(&OpenCodeSessions, context, &run) {
        Err(Failure::Refused(refused)) if OpenCodeSessions.find(id, context)?.is_none() => {
            Err(refusal(SessionRefusal::NotFound, refused.detail))
        }
        printed => printed,
    }
}

pub struct OpenCodeSessions;

impl CliSessions for OpenCodeSessions {
    fn cli(&self) -> CliName {
        CliName::Opencode
    }

    fn name(&self) -> &'static str {
        "OpenCode"
    }

    fn command(&self) -> &'static str {
        "opencode"
    }

    fn own_folder(&self) -> Option<&'static str> {
        Some(".opencode/bin")
    }

    fn proven_versions(&self) -> &'static [&'static str] {
        OPENCODE_SEED_VERSIONS
    }

    fn list(
        &self,
        folder: Option<&str>,
        context: &SessionContext,
    ) -> Result<Vec<SessionInfo>, Failure> {
        let Some(program) = program_of(self, context) else {
            return Ok(Vec::new());
        };
        let below = folder.map_or_else(String::new, |folder| {
            format!("&directory={}", encode_path_segment(folder))
        });
        let found = asked(&program, &format!("/api/session?{ALL}{below}"), context)?;
        let rows = found.as_ref().and_then(Value::as_array).unwrap_or_default();
        Ok(rows.iter().filter_map(info_of).collect())
    }

    fn find(&self, id: &str, context: &SessionContext) -> Result<Option<SessionInfo>, Failure> {
        let Some(program) = program_of(self, context).filter(|_| !id.is_empty()) else {
            return Ok(None);
        };
        let request = format!("/api/session/{}", encode_path_segment(id));
        match asked(&program, &request, context) {
            Err(Failure::Refused(_)) => Ok(None),
            found => Ok(found?.as_ref().and_then(info_of)),
        }
    }

    fn read(&self, source: &SessionAt, context: &SessionContext) -> Result<SessionRead, Failure> {
        let (text, path) = match source {
            SessionAt::File(file) => {
                let bytes = fs::read(named_file(file)?)?;
                (String::from_utf8_lossy(&bytes).into_owned(), file.clone())
            }
            SessionAt::Id(id) => (
                exported(id, context)?,
                format!("opencode session export {id}"),
            ),
        };
        let made = handoff_of_open_code(
            &text,
            &HandoffOptions {
                path: &path,
                secrets: &context.secrets,
                max_bytes: None,
            },
        );
        let parsed = parse_json(&text);
        read_as(
            made,
            folder_of(parsed.as_ref().and_then(|parsed| parsed.get("info"))),
        )
    }

    fn write(
        &self,
        handoff: &Handoff,
        target: &WriteTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let model = target.model.map(model_of).transpose()?;
        let folder = target.folder;
        let text = open_code_seed(
            handoff,
            &OpenCodeSeedOptions {
                ids: &RandomIds,
                clock: &SystemClock,
                folder,
                model: model.as_ref(),
                agent: None,
            },
        );
        let run = Run {
            program: target.program,
            args: &|held| {
                ["session", "import", "--directory", folder, held]
                    .map(str::to_owned)
                    .to_vec()
            },
            cwd: Some(folder),
            text: Some(&text),
        };
        printed_by(self, context, &run)?;
        let seed = parse_json(&text);
        let info = seed.as_ref().and_then(|seed| seed.get("info"));
        Ok(text_at(info, "id").unwrap_or("").to_owned())
    }

    fn open(&self, session: &OpenTarget<'_>, program: &str) -> Command {
        Command {
            program: program.to_owned(),
            args: ["--session", session.id, session.folder]
                .map(str::to_owned)
                .to_vec(),
            cwd: session.folder.to_owned(),
        }
    }
}
