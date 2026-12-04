//! What a rotation covers when history outgrows its pool, and the summary's size cap.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::slice;
use std::sync::LazyLock;

use nyaaai_contract::pattern::Pattern;
use nyaaai_contract::shapes::history::{HistoryMessages, HistoryPart, HistoryRun, HistoryStep};
use nyaaai_contract::shapes::thread::{Coverage, CoveredMessage, CoveredStep};
use nyaaai_contract::text::{
    cut_after, cut_before, head_of, is_space, last_index_of_text, slice_text, text_length,
    trim_text,
};

use super::budget::{Budget, TokenEstimator, history_chars};
use crate::thread::effects::stale_reads;
use crate::thread::entries::call_key;
use crate::thread::fold::{step_turn, turns_of};

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq)]
pub struct Rotation {
    /// Whole runs, then what leaves of the protected runs.
    pub summarize: Vec<HistoryRun>,
    pub keep: Vec<HistoryRun>,
    /// Call keys whose results are left out.
    pub elide: Vec<String>,
    pub runs: Vec<String>,
    pub steps: Vec<CoveredStep>,
    pub messages: Vec<CoveredMessage>,
}

/// What a coverage merge reads of a plan.
#[derive(Debug, Clone, Copy)]
pub struct PlanCover<'a> {
    pub elide: &'a [String],
    pub runs: &'a [String],
    pub steps: &'a [CoveredStep],
    pub messages: &'a [CoveredMessage],
}

impl<'a> From<&'a Rotation> for PlanCover<'a> {
    fn from(plan: &'a Rotation) -> Self {
        Self {
            elide: &plan.elide,
            runs: &plan.runs,
            steps: &plan.steps,
            messages: &plan.messages,
        }
    }
}

////////////////////////////////
//  Constants

static HEADING: LazyLock<Pattern> = LazyLock::new(|| {
    Pattern::compile("^## [^\\r\\n]*(?:\\r?\\n|$)", "m").expect("a fixed pattern")
});
/// Sections a cap trims, first to last.
const CUT_ORDER: [&str; 3] = ["Files and artifacts", "Current state", "Decisions"];
const TRIMMED: &str = "[trimmed]\n";

////////////////////////////////
//  Functions & Helpers

fn run_chars(run: &HistoryRun, elided: &HashSet<String>) -> i64 {
    history_chars(&turns_of(slice::from_ref(run), elided, true)) as i64
}

fn step_chars(step: &HistoryStep, elided: &HashSet<String>) -> i64 {
    history_chars(&[step_turn(step, elided, true)]) as i64
}

fn leads(part: &HistoryMessages) -> bool {
    part.after.is_none() && part.last.is_none()
}

/// The run and id of the last message a person sent.
fn last_message_of(runs: &[HistoryRun]) -> Option<(&str, &str)> {
    runs.iter().rev().find_map(|run| {
        let mut said = run.messages.iter().flat_map(|part| &part.messages);
        let last = said.rfind(|message| message.engine.is_none())?;
        Some((run.run_id.as_str(), last.id.as_str()))
    })
}

pub fn select_run(
    run: &HistoryRun,
    step_ids: &HashSet<String>,
    message_ids: &HashSet<String>,
) -> HistoryRun {
    HistoryRun {
        run_id: run.run_id.clone(),
        messages: run
            .messages
            .iter()
            .filter_map(|part| {
                let messages: Vec<_> = part
                    .messages
                    .iter()
                    .filter(|message| message_ids.contains(&message.id))
                    .cloned()
                    .collect();
                (!messages.is_empty()).then(|| HistoryMessages {
                    messages,
                    ..part.clone()
                })
            })
            .collect(),
        steps: run
            .steps
            .iter()
            .filter(|step| step_ids.contains(&step.id))
            .cloned()
            .collect(),
    }
}

pub fn without_run(
    run: &HistoryRun,
    step_ids: &HashSet<String>,
    message_ids: &HashSet<String>,
) -> HistoryRun {
    let steps = run
        .steps
        .iter()
        .map(|step| step.id.clone())
        .filter(|id| !step_ids.contains(id))
        .collect();
    let messages = run
        .messages
        .iter()
        .flat_map(|part| &part.messages)
        .map(|message| message.id.clone())
        .filter(|id| !message_ids.contains(id))
        .collect();
    select_run(run, &steps, &messages)
}

/// What a plan has taken so far.
struct Taken<'a> {
    last_message: Option<(&'a str, &'a str)>,
    chars: i64,
    messages: Vec<CoveredMessage>,
    /// By the run's place in the list.
    message_ids: HashMap<usize, HashSet<String>>,
}

impl Taken<'_> {
    fn remove_message(&mut self, at: usize, run: &HistoryRun, id: &str, text: &str) {
        if self.last_message == Some((run.run_id.as_str(), id)) {
            return;
        }
        if self
            .message_ids
            .get(&at)
            .is_some_and(|ids| ids.contains(id))
        {
            return;
        }
        self.message_ids
            .entry(at)
            .or_default()
            .insert(id.to_owned());
        self.messages.push(CoveredMessage {
            run_id: run.run_id.clone(),
            message_id: id.to_owned(),
        });
        self.chars -= text_length(text) as i64;
    }
}

fn unique_strings(values: impl IntoIterator<Item = String>) -> Vec<String> {
    unique_by(values, Clone::clone)
}

fn unique_by<T, K: Hash + Eq>(
    values: impl IntoIterator<Item = T>,
    key_of: impl Fn(&T) -> K,
) -> Vec<T> {
    let mut found = HashSet::new();
    values
        .into_iter()
        .filter(|value| found.insert(key_of(value)))
        .collect()
}

/// Stale reads, then oldest runs, then old steps. Keeps the current run's newest step and the last message.
pub fn plan_rotation(
    runs: &[HistoryRun],
    budget: &Budget,
    estimator: &TokenEstimator,
    current: &str,
    locked: &[String],
    carried_chars: f64,
) -> Rotation {
    let mut elide = unique_strings(locked.iter().cloned());
    let locked_keys: HashSet<String> = elide.iter().cloned().collect();
    let full_size: i64 = runs.iter().map(|run| run_chars(run, &locked_keys)).sum();
    if estimator.estimate(full_size as f64 + carried_chars) <= budget.pool_tokens {
        return Rotation {
            summarize: Vec::new(),
            keep: runs.to_vec(),
            elide,
            runs: Vec::new(),
            steps: Vec::new(),
            messages: Vec::new(),
        };
    }

    let fits = |chars: i64| estimator.estimate(chars as f64) <= budget.keep_tokens;
    for key in stale_reads(runs, &locked_keys, Some(current)) {
        if !locked_keys.contains(&key) {
            elide.push(key);
        }
    }
    let elided: HashSet<String> = elide.iter().cloned().collect();
    let last_message = last_message_of(runs);
    let last_run = last_message.map(|(run_id, _)| run_id);
    // No request has carried its results.
    let newest = runs
        .iter()
        .find(|run| run.run_id == current)
        .and_then(|run| run.steps.last())
        .map(|step| step.id.as_str());
    let mut taken = Taken {
        last_message,
        chars: runs.iter().map(|run| run_chars(run, &elided)).sum(),
        messages: Vec::new(),
        message_ids: HashMap::new(),
    };
    let mut summarize = Vec::new();
    let mut removed_runs: Vec<String> = Vec::new();
    let mut removed_steps = Vec::new();
    let mut removed_step_ids: HashMap<usize, HashSet<String>> = HashMap::new();

    for run in runs {
        if fits(taken.chars) {
            break;
        }
        if run.run_id == current || Some(run.run_id.as_str()) == last_run {
            continue;
        }
        removed_runs.push(run.run_id.clone());
        summarize.push(run.clone());
        taken.chars -= run_chars(run, &elided);
    }

    for (place, run) in runs.iter().enumerate() {
        if fits(taken.chars) {
            break;
        }
        if run.run_id != current && Some(run.run_id.as_str()) != last_run {
            continue;
        }
        for (at, step) in run.steps.iter().enumerate() {
            if fits(taken.chars) {
                break;
            }
            if run.run_id == current && Some(step.id.as_str()) == newest {
                continue;
            }
            if !removed_step_ids
                .entry(place)
                .or_default()
                .insert(step.id.clone())
            {
                continue;
            }
            removed_steps.push(CoveredStep {
                run_id: run.run_id.clone(),
                step_id: step.id.clone(),
            });
            taken.chars -= step_chars(step, &elided);
            for part in &run.messages {
                if part.after.as_deref() == Some(step.id.as_str()) || (at == 0 && leads(part)) {
                    for message in &part.messages {
                        taken.remove_message(place, run, &message.id, &message.text);
                    }
                }
            }
        }
        if fits(taken.chars) {
            continue;
        }
        for part in &run.messages {
            for message in &part.messages {
                taken.remove_message(place, run, &message.id, &message.text);
            }
        }
    }

    let none = HashSet::new();
    let removed_of = |place: usize| {
        let steps = removed_step_ids.get(&place);
        let messages = taken.message_ids.get(&place);
        (steps.is_some() || messages.is_some())
            .then(|| (steps.unwrap_or(&none), messages.unwrap_or(&none)))
    };
    for (place, run) in runs.iter().enumerate() {
        if removed_runs.contains(&run.run_id) {
            continue;
        }
        let Some((steps, messages)) = removed_of(place) else {
            continue;
        };
        let removed = select_run(run, steps, messages);
        if run_chars(&removed, &none) > 0 {
            summarize.push(removed);
        }
    }

    let keep = runs
        .iter()
        .enumerate()
        .filter(|(_, run)| !removed_runs.contains(&run.run_id))
        .map(|(place, run)| match removed_of(place) {
            None => run.clone(),
            Some((steps, messages)) => without_run(run, steps, messages),
        })
        .collect();
    Rotation {
        summarize,
        keep,
        elide,
        runs: removed_runs,
        steps: removed_steps,
        messages: taken.messages,
    }
}

fn step_key(step: &CoveredStep) -> String {
    format!("{}\n{}", step.run_id, step.step_id)
}

fn message_key(message: &CoveredMessage) -> String {
    format!("{}\n{}", message.run_id, message.message_id)
}

fn owns_call(step: &HistoryStep, key: &str) -> bool {
    step.parts.iter().any(|part| match part {
        HistoryPart::Call(call) => call_key(&step.id, call.index) == key,
        _ => false,
    })
}

/// The current run is affected when the plan adds anything.
pub fn merge_coverage(
    covers: &Coverage,
    plan: PlanCover<'_>,
    runs: &[HistoryRun],
    current: &str,
) -> Coverage {
    let mut affected: Vec<String> = covers.affected_runs.clone();
    affected.extend(plan.runs.iter().cloned());
    affected.extend(plan.steps.iter().map(|step| step.run_id.clone()));
    affected.extend(plan.messages.iter().map(|message| message.run_id.clone()));
    let prior_steps: HashSet<String> = covers.steps.iter().map(step_key).collect();
    let prior_messages: HashSet<String> = covers.messages.iter().map(message_key).collect();
    if !plan.runs.is_empty()
        || plan
            .steps
            .iter()
            .any(|step| !prior_steps.contains(&step_key(step)))
        || plan
            .messages
            .iter()
            .any(|message| !prior_messages.contains(&message_key(message)))
        || plan.elide.iter().any(|key| !covers.elided.contains(key))
    {
        affected.push(current.to_owned());
    }
    for key in plan.elide {
        let owner = runs
            .iter()
            .find(|run| run.steps.iter().any(|step| owns_call(step, key)));
        if let Some(owner) = owner {
            affected.push(owner.run_id.clone());
        }
    }
    Coverage {
        runs: unique_strings(covers.runs.iter().chain(plan.runs).cloned()),
        steps: unique_by(covers.steps.iter().chain(plan.steps).cloned(), step_key),
        messages: unique_by(
            covers.messages.iter().chain(plan.messages).cloned(),
            message_key,
        ),
        affected_runs: unique_strings(affected),
        elided: unique_strings(plan.elide.iter().cloned()),
    }
}

/// In order. Affected runs do not count.
pub fn same_coverage(left: &Coverage, right: &Coverage) -> bool {
    left.runs == right.runs
        && left.steps == right.steps
        && left.messages == right.messages
        && left.elided == right.elided
}

fn without_leading_breaks(text: &str) -> &str {
    text.trim_start_matches('\n')
}

fn without_trailing_breaks(text: &str) -> &str {
    text.trim_end_matches('\n')
}

fn hard_cut(text: &str, at: usize) -> usize {
    let cut = cut_before(text, at);
    if cut > 0 { cut } else { cut_after(text, at) }
}

/// Prefers breaks past half the size. No empty chunk but for empty text.
pub fn chunks_of(text: &str, max_chars: f64) -> Vec<String> {
    let size = 1f64.max(max_chars.floor());
    let half = size / 2.0;
    let mut chunks = Vec::new();
    let mut rest = text;
    while text_length(rest) as f64 > size {
        // Below the length, so whole.
        let limit = size as usize;
        let past_half = |found: Option<usize>| found.filter(|at| *at as f64 >= half);
        let at = past_half(last_index_of_text(rest, "\n\n", limit))
            .or_else(|| past_half(last_index_of_text(rest, "\n", limit)))
            .unwrap_or_else(|| hard_cut(rest, limit));
        let chunk = without_trailing_breaks(slice_text(rest, 0, at));
        if !chunk.is_empty() {
            chunks.push(chunk.to_owned());
        }
        rest = without_leading_breaks(slice_text(rest, at, usize::MAX));
    }
    if !rest.is_empty() || chunks.is_empty() {
        chunks.push(rest.to_owned());
    }
    chunks
}

fn end_trimmed(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

struct Section {
    heading: String,
    body: String,
}

fn joined(preamble: &str, parts: &[Section]) -> String {
    let mut text = preamble.to_owned();
    for part in parts {
        text.push_str(&part.heading);
        text.push_str(&part.body);
    }
    text
}

/// Trims "Files and artifacts", "Current state", then "Decisions" to fit, then cuts the end.
pub fn cap_summary_to_budget(summary: &str, max_size: usize) -> String {
    if text_length(summary) <= max_size {
        return summary.to_owned();
    }
    let headings = HEADING.find_all(summary);
    let Some(first) = headings.first() else {
        return head_of(summary, max_size).to_owned();
    };
    let preamble = slice_text(summary, 0, first.start);
    let mut parts: Vec<Section> = headings
        .iter()
        .enumerate()
        .map(|(index, heading)| Section {
            heading: heading.text.clone(),
            body: slice_text(
                summary,
                heading.end,
                headings
                    .get(index + 1)
                    .map_or(usize::MAX, |next| next.start),
            )
            .to_owned(),
        })
        .collect();
    let marker = text_length(TRIMMED);
    for title in CUT_ORDER {
        let wanted = format!("## {title}");
        let Some(found) = parts
            .iter()
            .position(|part| trim_text(&part.heading) == wanted)
        else {
            continue;
        };
        let current = text_length(&joined(preamble, &parts));
        if current <= max_size {
            break;
        }
        let excess = current - max_size;
        let part = &mut parts[found];
        let body = text_length(&part.body);
        if body <= marker {
            continue;
        }
        // The line feed before the marker counts.
        let keep = body.saturating_sub(excess + marker + 1);
        let kept = end_trimmed(head_of(&part.body, keep));
        let feed = if keep == 0 { "" } else { "\n" };
        part.body = format!("{kept}{feed}{TRIMMED}");
    }
    let capped = joined(preamble, &parts);
    if text_length(&capped) <= max_size {
        capped
    } else {
        head_of(&capped, max_size).to_owned()
    }
}
