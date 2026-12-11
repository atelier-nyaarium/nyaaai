//! OpenCode's sessions, through its CLI.

use std::fs;
use std::time::Duration;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::id::RandomIds;
use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::shapes::handoff::Handoff;
use nyaaai_contract::shapes::sessions::{
    CliName, Command, SessionInfo, SessionRead, SessionRefusal, StoreLoad,
};
use nyaaai_contract::text::encode_path_segment;
use nyaaai_contract::time::{Clock, SystemClock};

use super::compact::{
    OpenCodeCompactPorts, OpenCodeCut, OpenCodeSummary, open_code_clone, open_code_compacted,
    open_code_cut, open_code_summary,
};
use super::handoff::handoff_of_open_code;
use super::seed::{OPENCODE_SEED_VERSIONS, OpenCodeModel, OpenCodeSeedOptions, open_code_seed};
use crate::cli_run::unless_cancelled;
use crate::cli_sessions::{
    CliSessions, CompactSessionTarget, Failure, MoveTarget, OpenTarget, Run, SessionAt,
    SessionContext, WriteTarget, kept_text, named_file, no_summary, not_installed, printed_by,
    program_of, read_as, refusal, too_short, unknown_session,
};
use crate::handoff_reader::{HandoffOptions, row_of, text_at};
use crate::session_load::open_code_load;

/// A session's export, and the folder it goes under.
struct Held {
    text: String,
    folder: Option<String>,
}

/// A whole session was moved on these by hand.
const OPENCODE_MOVE_VERSIONS: &[&str] = &["2.4.3"];

/// A session was compacted on these by hand.
const OPENCODE_COMPACT_VERSIONS: &[&str] = &["2.4.3"];

/// Its own default is 50.
const ALL: &str = "limit=100000&order=desc&parentID=null&archived=false";

/// Between looks at a clone for its compaction.
const COMPACT_POLL_MS: u64 = 1000;

/// A clone's compaction, when the context names no time.
const COMPACT_WAIT_MS: u64 = 180_000;

/// Parents followed up from a running session before giving up.
const ANCESTRY_DEPTH: usize = 64;

/// The longest a wait for a cancel checks in.
const CANCEL_STEP_MS: u64 = 50;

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

/// An export that names its session.
fn whole(id: &str, context: &SessionContext) -> Result<String, Failure> {
    let text = exported(id, context)?;
    let parsed = parse_json(&text);
    if text_at(parsed.as_ref().and_then(|parsed| parsed.get("info")), "id") != Some(id) {
        return Err(refusal(
            SessionRefusal::Damaged,
            format!("OpenCode's export of session {id} does not read."),
        ));
    }
    Ok(text)
}

/// Refuses a session with a subagent still running. The delete before an import takes every subagent session with it.
fn no_subagent_running(
    id: &str,
    program: &str,
    act: &str,
    context: &SessionContext,
) -> Result<(), Failure> {
    let running = asked(program, "/api/session/active", context)?;
    let running: Vec<String> = row_of(running.as_ref())
        .map(|held| held.keys().map(str::to_owned).collect())
        .unwrap_or_default();
    for other in running {
        let mut at = Some(other.clone());
        let mut step = 0;
        while let Some(held) = at
            .as_deref()
            .filter(|held| *held != id && step < ANCESTRY_DEPTH)
        {
            let request = format!("/api/session/{}", encode_path_segment(held));
            at =
                text_at(asked(program, &request, context)?.as_ref(), "parentID").map(str::to_owned);
            step += 1;
        }
        if other != id && at.as_deref() == Some(id) {
            return Err(refusal(
                SessionRefusal::NotSupported,
                format!("OpenCode session {id} has a subagent still running and cannot be {act}."),
            ));
        }
    }
    Ok(())
}

/// Deletes a session and imports `made` under its id. Past the delete it runs whole, stopped or not.
/// Answers whether `made` landed. One that did not goes back as `was`; one that cannot leaves `was` in a file the refusal names.
fn replaced(
    id: &str,
    program: &str,
    made: &Held,
    was: &Held,
    context: &SessionContext,
) -> Result<bool, Failure> {
    let whole = SessionContext {
        cancel: None,
        ..context.clone()
    };
    let into = |held: &Held| -> Result<Option<SessionInfo>, Failure> {
        let under: Vec<String> = held.folder.as_ref().map_or_else(Vec::new, |folder| {
            vec!["--directory".to_owned(), folder.clone()]
        });
        let args = |file: &str| {
            let mut args = vec!["session".to_owned(), "import".to_owned()];
            args.extend(under.iter().cloned());
            args.push(file.to_owned());
            args
        };
        let run = Run {
            program,
            args: &args,
            cwd: Some(held.folder.as_deref().unwrap_or(context.home.as_str())),
            text: Some(&held.text),
        };
        // An import that changed nothing also exits 0.
        match printed_by(&OpenCodeSessions, &whole, &run) {
            Ok(_) => OpenCodeSessions.find(id, &whole),
            Err(_) => Ok(None),
        }
    };
    unless_cancelled(context.cancel.as_ref())?;
    let delete = Run {
        program,
        args: &|_| ["session", "delete", id].map(str::to_owned).to_vec(),
        cwd: None,
        text: None,
    };
    printed_by(&OpenCodeSessions, &whole, &delete)?;
    let landed = into(made)?;
    if let Some(landed) = &landed {
        if made.folder.is_none() || landed.folder == made.folder {
            return Ok(true);
        }
        let folder = landed
            .folder
            .clone()
            .unwrap_or_else(|| "another folder".to_owned());
        return Err(refusal(
            SessionRefusal::Failed,
            format!("OpenCode kept session {id} in {folder}."),
        ));
    }
    if into(was)?.is_some() {
        return Ok(false);
    }
    let kept = kept_text(&format!("{id}.json"), &was.text, context)?;
    Err(refusal(
        SessionRefusal::Failed,
        format!("OpenCode did not take session {id} back. Its export is kept in {kept}."),
    ))
}

/// The clone a summary is asked of, deleted however the wait ends.
struct CloneGuard<'a> {
    program: &'a str,
    id: String,
    context: SessionContext,
}

impl Drop for CloneGuard<'_> {
    fn drop(&mut self) {
        let delete = Run {
            program: self.program,
            args: &|_| {
                ["session", "delete", self.id.as_str()]
                    .map(str::to_owned)
                    .to_vec()
            },
            cwd: None,
            text: None,
        };
        let _ = printed_by(&OpenCodeSessions, &self.context, &delete);
    }
}

/// Waits `ms`, or less when the token is cancelled.
fn paused(cancel: Option<&CancelToken>, ms: u64) -> Result<(), Failure> {
    let mut left = ms;
    loop {
        unless_cancelled(cancel)?;
        if left == 0 {
            return Ok(());
        }
        let step = left.min(CANCEL_STEP_MS);
        std::thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

/// OpenCode's own summary of what stands above a cut. It compacts a clone, which is then deleted.
fn summarized(
    program: &str,
    text: &str,
    cut: &OpenCodeCut,
    folder: Option<&str>,
    context: &SessionContext,
) -> Result<String, Failure> {
    let clone = open_code_clone(text, cut, &RandomIds);
    let parsed = parse_json(&clone);
    let id = text_at(parsed.as_ref().and_then(|parsed| parsed.get("info")), "id")
        .unwrap_or("")
        .to_owned();
    let under: Vec<String> = folder.map_or_else(Vec::new, |folder| {
        vec!["--directory".to_owned(), folder.to_owned()]
    });
    let args = |file: &str| {
        let mut args = vec!["session".to_owned(), "import".to_owned()];
        args.extend(under.iter().cloned());
        args.push(file.to_owned());
        args
    };
    let run = Run {
        program,
        args: &args,
        cwd: Some(folder.unwrap_or(context.home.as_str())),
        text: Some(&clone),
    };
    printed_by(&OpenCodeSessions, context, &run)?;
    let whole = SessionContext {
        cancel: None,
        ..context.clone()
    };
    let _guard = CloneGuard {
        program,
        id: id.clone(),
        context: whole,
    };
    let request = format!("/api/session/{}/compact", encode_path_segment(&id));
    let post = Run {
        program,
        args: &|_| {
            ["api", "post", request.as_str(), "-d", "{}"]
                .map(str::to_owned)
                .to_vec()
        },
        cwd: None,
        text: None,
    };
    printed_by(&OpenCodeSessions, context, &post)?;
    // The request answers at once; the compaction lands later.
    let waited = context.timeout_ms.unwrap_or(COMPACT_WAIT_MS);
    let until = SystemClock
        .now_ms()
        .saturating_add(i64::try_from(waited).unwrap_or(i64::MAX));
    loop {
        match open_code_summary(&exported(&id, context)?, cut.above.len()) {
            OpenCodeSummary::Summary(summary) => return Ok(summary),
            OpenCodeSummary::Failed => return Err(no_summary(&OpenCodeSessions)),
            OpenCodeSummary::Pending => {}
        }
        if SystemClock.now_ms() >= until {
            return Err(no_summary(&OpenCodeSessions));
        }
        paused(context.cancel.as_ref(), COMPACT_POLL_MS)?;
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

    fn moved_versions(&self) -> &'static [&'static str] {
        OPENCODE_MOVE_VERSIONS
    }

    /// Out as an export, deleted, and in again under the folder. A reply's response id and finish reason are lost.
    fn move_to(&self, session: &MoveTarget<'_>, context: &SessionContext) -> Result<(), Failure> {
        let (id, folder, program) = (session.id, session.folder, session.program);
        let Some(held) = self.find(id, context)? else {
            return Err(unknown_session(self, id));
        };
        if held.folder.as_deref() == Some(folder) {
            return Ok(());
        }
        no_subagent_running(id, program, "moved", context)?;
        let text = whole(id, context)?;
        let made = Held {
            text: text.clone(),
            folder: Some(folder.to_owned()),
        };
        let was = Held {
            text,
            folder: held.folder,
        };
        if !replaced(id, program, &made, &was, context)? {
            return Err(refusal(
                SessionRefusal::Failed,
                format!("OpenCode did not take session {id} in {folder}."),
            ));
        }
        Ok(())
    }

    /// OpenCode's own summary of what stands above the cut, made on a clone, goes in as its compaction message.
    fn compacted_versions(&self) -> &'static [&'static str] {
        OPENCODE_COMPACT_VERSIONS
    }

    fn compact(
        &self,
        session: &CompactSessionTarget<'_>,
        context: &SessionContext,
    ) -> Result<String, Failure> {
        let (id, program, keep_bytes) = (session.id, session.program, session.keep_bytes);
        let Some(held) = self.find(id, context)? else {
            return Err(unknown_session(self, id));
        };
        no_subagent_running(id, program, "compacted", context)?;
        let text = whole(id, context)?;
        let Some(cut) = open_code_cut(&text, keep_bytes) else {
            return Err(too_short(id));
        };
        let summary = summarized(program, &text, &cut, held.folder.as_deref(), context)?;
        let was = Held {
            text: text.clone(),
            folder: held.folder.clone(),
        };
        let made = Held {
            text: open_code_compacted(
                &text,
                &cut,
                &summary,
                &OpenCodeCompactPorts {
                    ids: &RandomIds,
                    clock: &SystemClock,
                },
            ),
            folder: held.folder,
        };
        if !replaced(id, program, &made, &was, context)? {
            return Err(refusal(
                SessionRefusal::Failed,
                format!(
                    "OpenCode failed to save the compacted session. Session {id} is unchanged."
                ),
            ));
        }
        Ok(id.to_owned())
    }

    fn load(&self, id: &str, context: &SessionContext) -> Result<StoreLoad, Failure> {
        let text = exported(id, context)?;
        let program = program_of(&OpenCodeSessions, context);
        // A window is its service's to give; the count stands without one.
        let models = match program {
            None => None,
            Some(program) => asked(&program, "/api/model", context).ok().flatten(),
        };
        unless_cancelled(context.cancel.as_ref())?;
        Ok(open_code_load(&text, models.as_ref()))
    }
}
