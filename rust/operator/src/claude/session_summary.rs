//! A summary made by the CLI, on a clone.

use std::io;

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::session_cut::{CutRefused, SessionIndex};
use nyaaai_contract::text::trim_text;

use crate::handoff::{handoff_notes, paragraphs, turn_texts};

use super::handoff::{ClaudeHandoffOptions, handoff_of_claude};
use super::session_cut::{
    CutError, CutPorts, CutRefusal, create_session, index_session, plan_clone, refused,
};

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
    let clone = index_session(ports.read_built(clone_id)?)?;
    let copied = u64::from(index.boundary.is_some());
    let summary_line = clone.boundary.as_ref().and_then(|live| live.summary_line);
    let standing = clone.standing.as_deref().unwrap_or("");
    let found =
        summary_line.filter(|_| clone.boundaries > copied && !trim_text(standing).is_empty());
    let Some(summary_line) = found else {
        let said = if run.said.is_empty() {
            ".".to_owned()
        } else {
            format!(": {}", run.said)
        };
        return Ok(Err(refused(
            CutRefusal::CompactFailed,
            &format!("Claude Code made no summary{said}"),
        )));
    };

    // Rows below are the command's own.
    let rows = ports.read_built(clone_id)?.take(summary_line as usize);
    let path = ports.built_path(clone_id);
    let options = ClaudeHandoffOptions {
        path: &path,
        secrets: &[],
        body_of: None,
        max_bytes: None,
    };
    let made = match handoff_of_claude(rows, &options)? {
        Ok(made) => made,
        Err(refusal) => {
            return Ok(Err(refused(CutRefusal::CompactFailed, &refusal.detail)));
        }
    };
    let handoff = made.handoff;
    let mut texts: Vec<String> = vec![handoff.summary.clone().unwrap_or_default()];
    let mut bare = handoff.clone();
    bare.files.clear();
    texts.extend(handoff_notes(&bare));
    texts.extend(turn_texts(&handoff.entries));
    let text = paragraphs(&texts);
    Ok(Ok(SummaryMade {
        summary_text: text.replace(&path, &ports.source_path()),
    }))
}
