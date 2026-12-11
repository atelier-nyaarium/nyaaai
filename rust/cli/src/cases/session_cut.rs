//! Session cut cases.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::rc::Rc;

use nyaaai_contract::id::{CountedIds, Ids};
use nyaaai_contract::time::{Clock, SteppedClock};
use nyaaai_operator::claude::session_cut::{
    self as operator, CutPorts, Lines, Summarizer, Summary, TurnPick, cut_session, index_session,
    plan_cut, verify_cut,
};
use nyaaai_operator::claude::session_file::{lines_of, session_lines};
use nyaaai_operator::claude::session_summary::{
    BuiltPorts, ClonePorts, CompactFuture, CompactRun, summarize_above as make_summary,
};

use super::session_file::bytes_of;
use nyaaai_testkit::cases::{Outcome, block_on, failed};
use nyaaai_testkit::claude_session::CLI_VERSION;

use super::shapes::*;

fn rows_of(source: &SessionSource) -> Outcome<Vec<String>> {
    let bytes = match (&source.base64, &source.lines) {
        (Some(encoded), _) => bytes_of(encoded)?,
        (None, Some(lines)) => {
            let mut text = lines.join("\n");
            text.push('\n');
            text.into_bytes()
        }
        (None, None) => return Err("a file source is read as a stream only".to_owned()),
    };
    Ok(lines_of(&bytes))
}

/// Files stream. Rows preload.
fn stream_of(source: &SessionSource) -> Outcome<Lines<'static>> {
    Ok(match &source.file {
        Some(file) => Box::new(session_lines(Path::new(file)).map_err(failed)?),
        None => Box::new(rows_of(source)?.into_iter().map(Ok)),
    })
}

fn each(rows: &[String]) -> impl Iterator<Item = io::Result<String>> + '_ {
    rows.iter().cloned().map(Ok)
}

pub fn rehomed(input: SessionCutRehomedInput) -> Outcome<SessionCutRehomedResult> {
    let rows = input
        .rows
        .iter()
        .map(|row| operator::rehomed(row, &input.session_id))
        .collect();
    Ok(SessionCutRehomedResult { rows })
}

pub fn refoldered(input: SessionCutRefolderedInput) -> Outcome<SessionCutRefolderedResult> {
    let rows = input
        .rows
        .iter()
        .map(|row| operator::refoldered(row, &input.folder))
        .collect();
    Ok(SessionCutRefolderedResult { rows })
}

pub fn index(input: SessionCutIndexInput) -> Outcome<SessionCutIndexResult> {
    let index = index_session(stream_of(&input.source)?).map_err(failed)?;
    Ok(SessionCutIndexResult { index })
}

pub fn plan_clone(input: SessionCutPlanCloneInput) -> Outcome<SessionCutPlanCloneResult> {
    let index = index_session(stream_of(&input.source)?).map_err(failed)?;
    let plans = input
        .target_uuids
        .iter()
        .map(
            |target| match operator::plan_clone(&index, target, &input.cli_version) {
                Ok(plan) => SessionCutPlanCloneResultPlansItem::CutPlan(plan),
                Err(refused) => SessionCutPlanCloneResultPlansItem::CutRefused(refused),
            },
        )
        .collect();
    Ok(SessionCutPlanCloneResult { plans })
}

/// A clone that `/compact` extends by a script.
struct ClonePortsOver {
    rows: Vec<String>,
    ids: CountedIds,
    clock: SteppedClock,
    built: RefCell<HashMap<String, Vec<String>>>,
    order: RefCell<Vec<String>>,
    /// The clone as the command found it.
    seen: Rc<RefCell<Option<Vec<String>>>>,
    compact: SessionCutSummarizeAboveInputCompact,
}

impl CutPorts for ClonePortsOver {
    fn read(&self) -> io::Result<Lines<'_>> {
        Ok(Box::new(each(&self.rows)))
    }

    fn source_path(&self) -> String {
        "/sessions/old.jsonl".to_owned()
    }

    fn create(&self, session_id: &str, lines: &[String]) -> io::Result<()> {
        self.built
            .borrow_mut()
            .insert(session_id.to_owned(), lines.to_vec());
        let mut order = self.order.borrow_mut();
        if !order.iter().any(|held| held == session_id) {
            order.push(session_id.to_owned());
        }
        Ok(())
    }

    fn read_built(&self, session_id: &str) -> io::Result<Lines<'_>> {
        let rows = self
            .built
            .borrow()
            .get(session_id)
            .cloned()
            .unwrap_or_default();
        Ok(Box::new(rows.into_iter().map(Ok)))
    }

    fn discard(&self, session_id: &str) -> io::Result<()> {
        self.built.borrow_mut().remove(session_id);
        Ok(())
    }

    fn ids(&self) -> &dyn Ids {
        &self.ids
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn cli_version(&self) -> io::Result<String> {
        Ok(CLI_VERSION.to_owned())
    }
}

impl BuiltPorts for ClonePortsOver {
    fn built_path(&self, session_id: &str) -> String {
        format!("/sessions/{session_id}.jsonl")
    }
}

impl ClonePorts for ClonePortsOver {
    fn compact<'a>(&'a self, session_id: &'a str) -> CompactFuture<'a> {
        let rows = self
            .built
            .borrow()
            .get(session_id)
            .cloned()
            .unwrap_or_default();
        *self.seen.borrow_mut() = Some(rows.clone());
        let answer = match &self.compact.error {
            Some(error) => Err(io::Error::other(error.clone())),
            None => {
                let mut held = rows;
                held.extend(self.compact.rows.iter().cloned());
                self.built.borrow_mut().insert(session_id.to_owned(), held);
                Ok(CompactRun {
                    ok: self.compact.ok,
                    said: self.compact.said.clone(),
                })
            }
        };
        Box::pin(std::future::ready(answer))
    }
}

pub fn summarize_above(
    input: SessionCutSummarizeAboveInput,
) -> Outcome<SessionCutSummarizeAboveResult> {
    let ports = ClonePortsOver {
        rows: rows_of(&input.source)?,
        ids: CountedIds::new("new-".to_owned()),
        clock: SteppedClock::new(0, 0),
        built: RefCell::default(),
        order: RefCell::default(),
        seen: Rc::default(),
        compact: input.compact,
    };
    let ended = block_on(make_summary(&ports, &input.target_uuid))?;
    let clone = ports.seen.borrow().clone();
    let left: Vec<String> = {
        let built = ports.built.borrow();
        ports
            .order
            .borrow()
            .iter()
            .filter(|id| built.contains_key(*id))
            .cloned()
            .collect()
    };
    let (error, result) = match ended {
        Err(error) => (Some(error.to_string()), None),
        Ok(Err(refused)) => (
            None,
            Some(SessionCutSummarizeAboveResultResult::CutRefused(refused)),
        ),
        Ok(Ok(made)) => (
            None,
            Some(SessionCutSummarizeAboveResultResult::Object(
                SessionCutSummarizeAboveResultResultObject {
                    summary_text: made.summary_text,
                },
            )),
        ),
    };
    Ok(SessionCutSummarizeAboveResult {
        error,
        result,
        clone,
        left,
    })
}

pub fn plan(input: SessionCutPlanInput) -> Outcome<SessionCutPlanResult> {
    let index = index_session(stream_of(&input.source)?).map_err(failed)?;
    let plans = input
        .requests
        .iter()
        .map(
            |request| match plan_cut(&index, request, &input.cli_version) {
                Ok(plan) => SessionCutPlanResultPlansItem::CutPlan(plan),
                Err(refused) => SessionCutPlanResultPlansItem::CutRefused(refused),
            },
        )
        .collect();
    Ok(SessionCutPlanResult { plans })
}

/// Answers at once.
type Answer = dyn Fn(Option<&str>, &[String]) -> io::Result<String>;

struct MemoryPorts {
    rows: Vec<String>,
    source_path: String,
    ids: CountedIds,
    clock: SteppedClock,
    cli_version: String,
    summarize: Option<Immediate>,
    /// Last rows the built file loses.
    lost: usize,
    built: RefCell<HashMap<String, Vec<String>>>,
}

impl CutPorts for MemoryPorts {
    fn read(&self) -> io::Result<Lines<'_>> {
        Ok(Box::new(each(&self.rows)))
    }

    fn source_path(&self) -> String {
        self.source_path.clone()
    }

    fn create(&self, session_id: &str, lines: &[String]) -> io::Result<()> {
        let held = lines[..lines.len().saturating_sub(self.lost)].to_vec();
        self.built.borrow_mut().insert(session_id.to_owned(), held);
        Ok(())
    }

    fn read_built(&self, session_id: &str) -> io::Result<Lines<'_>> {
        let rows = self
            .built
            .borrow()
            .get(session_id)
            .cloned()
            .unwrap_or_default();
        Ok(Box::new(rows.into_iter().map(Ok)))
    }

    fn discard(&self, session_id: &str) -> io::Result<()> {
        self.built.borrow_mut().remove(session_id);
        Ok(())
    }

    fn ids(&self) -> &dyn Ids {
        &self.ids
    }

    fn clock(&self) -> &dyn Clock {
        &self.clock
    }

    fn cli_version(&self) -> io::Result<String> {
        Ok(self.cli_version.clone())
    }

    fn summarizer(&self) -> Option<&dyn Summarizer> {
        self.summarize.as_ref().map(|held| held as &dyn Summarizer)
    }
}

/// Answers at once.
struct Immediate(Box<Answer>);

impl Summarizer for Immediate {
    fn summarize<'a>(&'a self, standing: Option<&'a str>, rows: &'a [String]) -> Summary<'a> {
        Box::pin(std::future::ready((self.0)(standing, rows)))
    }
}

pub fn cut(input: SessionCutCutInput) -> Outcome<SessionCutCutResult> {
    let summarized: Rc<RefCell<Option<SessionCutCutResultSummarized>>> = Rc::default();
    let summarize = input.summary.clone().map(|summary| {
        let seen = Rc::clone(&summarized);
        let answer = move |standing: Option<&str>, rows: &[String]| {
            *seen.borrow_mut() = Some(SessionCutCutResultSummarized {
                standing: standing.map(str::to_owned),
                rows: rows.to_vec(),
            });
            Ok(summary.clone())
        };
        Immediate(Box::new(answer))
    });
    let ports = MemoryPorts {
        rows: rows_of(&input.source)?,
        source_path: input.source_path,
        ids: CountedIds::new(input.id_prefix),
        clock: SteppedClock::new(input.now_ms, 0),
        cli_version: input.cli_version,
        summarize,
        lost: input.lost.unwrap_or(0) as usize,
        built: RefCell::default(),
    };
    let outcome = match block_on(cut_session(&ports, &input.request))? {
        Ok(outcome) => outcome,
        Err(error) => {
            return Ok(SessionCutCutResult {
                error: Some(error.to_string()),
                result: None,
                built: None,
                summarized: None,
            });
        }
    };
    let (result, built) = match outcome {
        Ok(done) => {
            let built = ports.built.borrow().get(&done.session_id).cloned();
            (SessionCutCutResultResult::CutDone(done), built)
        }
        Err(refused) => (SessionCutCutResultResult::CutRefused(refused), None),
    };
    Ok(SessionCutCutResult {
        error: None,
        result: Some(result),
        built: Some(built),
        summarized: Some(summarized.borrow().clone()),
    })
}

pub fn verify(input: SessionCutVerifyInput) -> Outcome<SessionCutVerifyResult> {
    let rows = rows_of(&input.source)?;
    let problems =
        verify_cut(each(&rows), &input.session_id, input.paired, true).map_err(failed)?;
    Ok(SessionCutVerifyResult { problems })
}

fn whole(text: &str) -> String {
    text.to_owned()
}

fn after_first_line(text: &str) -> String {
    text.split_once('\n')
        .map_or(text, |(_, rest)| rest)
        .to_owned()
}

pub fn pick_turn(input: SessionCutPickTurnInput) -> Outcome<SessionCutPickTurnResult> {
    let rows = rows_of(&input.source)?;
    let index = index_session(each(&rows)).map_err(failed)?;
    let picked = input
        .picks
        .into_iter()
        .map(|pick| {
            let body_of: &dyn Fn(&str) -> String = match pick.body_of {
                BodyOf::Whole => &whole,
                BodyOf::AfterFirstLine => &after_first_line,
            };
            let wanted = TurnPick {
                at: pick.at,
                text: pick.text,
            };
            operator::pick_turn(&index, &wanted, body_of)
        })
        .collect();
    Ok(SessionCutPickTurnResult { picked })
}

/// The message a compaction by size cuts above, for each size kept.
pub fn pick_by_size(input: SessionCutPickBySizeInput) -> Outcome<SessionCutPickBySizeResult> {
    let rows = rows_of(&input.source)?;
    let index = index_session(each(&rows)).map_err(failed)?;
    let picked = input
        .keeps
        .into_iter()
        .map(|keep| operator::pick_by_size(&index, keep))
        .collect();
    Ok(SessionCutPickBySizeResult { picked })
}
