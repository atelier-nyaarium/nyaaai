//! A summary made by the CLI, on a clone.

use std::io;

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::session_cut::{CutRefused, SessionIndex};
use nyaaai_contract::text::trim_text;

use crate::handoff_reader::unreadable;

use super::handoff::folded_claude;
use super::session_cut::{
    CutError, CutPorts, CutRefusal, create_session, index_session, plan_clone, refused,
};
use super::session_row::{parse_row, text_of_key};

/// How `/compact` ended.
pub struct CompactRun {
    pub ok: bool,
    /// The end of what the CLI printed.
    pub said: String,
}

pub type CompactFuture<'a> = BoxFuture<'a, io::Result<CompactRun>>;

/// Ports that know a built session's path.
pub trait BuiltPorts: CutPorts {
    fn built_path(&self, session_id: &str) -> String;
}

/// `create` writes to the session's own folder.
pub trait ClonePorts: BuiltPorts {
    /// Runs `/compact`; settles once the CLI has exited.
    fn compact<'a>(&'a self, session_id: &'a str) -> CompactFuture<'a>;
}

pub struct SummaryMade {
    /// For a cut with `summary_as_is`.
    pub summary_text: String,
}

pub type SummaryOutcome = Result<SummaryMade, CutRefused>;

/// Where the command's own summary stands.
fn summary_line_of<Ports: ClonePorts + ?Sized>(
    ports: &Ports,
    clone_id: &str,
    before: &SessionIndex,
) -> io::Result<Option<usize>> {
    let clone = index_session(ports.read_built(clone_id)?)?;
    let copied = before.boundary.as_ref().map(|live| &live.uuid);
    let made = clone
        .boundary
        .as_ref()
        .filter(|made| Some(&made.uuid) != copied)
        .filter(|made| made.preserved_lines.len() == made.preserved.len())
        .filter(|_| !trim_text(clone.standing.as_deref().unwrap_or("")).is_empty());
    let Some((made, line)) = made.and_then(|made| Some((made, made.summary_line? as usize))) else {
        return Ok(None);
    };
    let Some(summary) = ports.read_built(clone_id)?.nth(line - 1) else {
        return Ok(None);
    };
    let row = parse_row(&summary?);
    let parent = row.as_ref().and_then(|row| text_of_key(row, "parentUuid"));
    Ok((parent == Some(made.uuid.as_str())).then_some(line))
}

/// Summarizes a session above a message; its file is only read.
pub async fn summarize_above<Ports: ClonePorts + ?Sized>(
    ports: &Ports,
    target_uuid: &str,
) -> Result<SummaryOutcome, CutError> {
    let index = index_session(ports.read()?)?;
    let plan = match plan_clone(&index, target_uuid, &ports.cli_version()?) {
        Ok(plan) => plan,
        Err(refusal) => return Ok(Err(refusal)),
    };

    let clone_id = create_session(ports, &index, &plan, None)?;
    let made = summarized(ports, &index, &clone_id).await;
    // A leftover clone loses no summary.
    let _ = ports.discard(&clone_id);
    made
}

/// Compacts the clone and reads its summary.
async fn summarized<Ports: ClonePorts + ?Sized>(
    ports: &Ports,
    index: &SessionIndex,
    clone_id: &str,
) -> Result<SummaryOutcome, CutError> {
    let run = ports.compact(clone_id).await?;
    let Some(summary_line) = summary_line_of(ports, clone_id, index)? else {
        let said = if run.said.is_empty() {
            ".".to_owned()
        } else {
            format!(": {}", run.said)
        };
        return Ok(Err(refused(
            CutRefusal::CompactFailed,
            &format!("Claude Code failed to produce a summary{said}"),
        )));
    };

    // Rows below are the command's own.
    let rows = ports.read_built(clone_id)?.take(summary_line);
    let Some(text) = folded_claude(rows)? else {
        let detail = unreadable().detail;
        return Ok(Err(refused(CutRefusal::CompactFailed, &detail)));
    };
    Ok(Ok(SummaryMade {
        summary_text: text.replace(&ports.built_path(clone_id), &ports.source_path()),
    }))
}
