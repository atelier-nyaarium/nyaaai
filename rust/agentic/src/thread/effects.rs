//! What the calls of a folded history touched.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use nyaaai_contract::shapes::history::{
    HistoryCall, HistoryPart, HistoryRead, HistoryRun, HistoryStep, VisibleFile,
};
use nyaaai_contract::shapes::thread::{CallEffect, CallEffectRead};
use nyaaai_contract::text::text_length;

use super::entries::call_key;
use crate::prompts::RESULT_ELIDED;

/// A read line range.
#[derive(Clone, Copy)]
struct Range {
    from: f64,
    to: f64,
}

/// What pages of one hash showed of a file.
struct Pages {
    hash: String,
    ranges: Vec<Range>,
    /// The file's last line, once a page reached it.
    last: Option<f64>,
}

pub fn file_key(scope: Option<&str>, file: &str) -> String {
    format!("file:{}:{file}", scope.unwrap_or(""))
}

/// Names what a read saw. A written or held file names nothing.
pub fn resource_key(effect: Option<&CallEffect>) -> Option<String> {
    match effect? {
        CallEffect::Read(read) => Some(file_key(read.scope.as_deref(), &read.file)),
        CallEffect::Resource(resource) => Some(resource.key.clone()),
        _ => None,
    }
}

pub fn calls_of(step: &HistoryStep) -> impl DoubleEndedIterator<Item = &HistoryCall> {
    step.parts.iter().filter_map(|part| match part {
        HistoryPart::Call(call) => Some(call),
        _ => None,
    })
}

/// Call keys of reads a later call made stale: the file was written, or read again over a range holding this one.
///
/// The last step of `current` is left alone, since no request has carried it. So is a result no longer than its placeholder.
/// A failed read and an elided one count for nothing. A write counts whatever its call came to.
pub fn stale_reads(
    runs: &[HistoryRun],
    elided: &HashSet<String>,
    current: Option<&str>,
) -> Vec<String> {
    let mut written: HashSet<String> = HashSet::new();
    let mut later: HashMap<String, Vec<Range>> = HashMap::new();
    let mut stale = Vec::new();
    let placeholder = text_length(RESULT_ELIDED);
    for run in runs.iter().rev() {
        for (back, step) in run.steps.iter().rev().enumerate() {
            let unseen = Some(run.run_id.as_str()) == current && back == 0;
            for call in calls_of(step).rev() {
                let read = match &call.effect {
                    Some(CallEffect::Written(effect)) => {
                        for file in &effect.files {
                            written.insert(file_key(effect.scope.as_deref(), file));
                        }
                        continue;
                    }
                    Some(CallEffect::Read(read)) if !call.is_error => read,
                    _ => continue,
                };
                if elided.contains(&call_key(&step.id, call.index)) {
                    continue;
                }
                let key = file_key(read.scope.as_deref(), &read.file);
                let reads = later.entry(key.clone()).or_default();
                let covered = reads
                    .iter()
                    .any(|range| range.from <= read.from && read.to <= range.to);
                let saves = text_length(&call.result) > placeholder;
                if !unseen && saves && (written.contains(&key) || covered) {
                    stale.push(call_key(&step.id, call.index));
                }
                reads.push(Range {
                    from: read.from,
                    to: read.to,
                });
            }
        }
    }
    stale
}

/// Whether ranges, joined, run from line 1 through `last`.
fn spans(ranges: &[Range], last: f64) -> bool {
    let mut sorted = ranges.to_vec();
    sorted.sort_by(|a, b| a.from.partial_cmp(&b.from).unwrap_or(Ordering::Equal));
    let mut reach = 0.0_f64;
    for range in sorted {
        if range.from > reach + 1.0 {
            return false;
        }
        reach = reach.max(range.to);
    }
    reach >= last
}

/// Files by key, in insertion order, and the pages read of each.
#[derive(Default)]
struct InView {
    files: Vec<(String, VisibleFile)>,
    paged: HashMap<String, Pages>,
}

impl InView {
    fn get(&self, key: &str) -> Option<&VisibleFile> {
        self.files
            .iter()
            .find(|(held, _)| held == key)
            .map(|(_, file)| file)
    }

    /// A held key keeps its place.
    fn set(&mut self, key: String, file: VisibleFile) {
        match self.files.iter_mut().find(|(held, _)| *held == key) {
            Some((_, held)) => *held = file,
            None => self.files.push((key, file)),
        }
    }

    /// A write ends the file's view and its pages.
    fn delete(&mut self, key: &str) {
        self.files.retain(|(held, _)| held != key);
        self.paged.remove(key);
    }

    /// A read's page, or what a write shows.
    fn seen(
        &mut self,
        file: &str,
        scope: Option<&str>,
        whole: bool,
        hash: Option<&str>,
        page: Option<&CallEffectRead>,
    ) {
        let key = file_key(scope, file);
        let joined = match hash {
            None => {
                self.paged.remove(&key);
                false
            }
            Some(hash) => {
                let pages = match self.paged.remove(&key) {
                    Some(held) if held.hash == hash => held,
                    _ => Pages {
                        hash: hash.to_owned(),
                        ranges: Vec::new(),
                        last: None,
                    },
                };
                let pages = self.paged.entry(key.clone()).or_insert(pages);
                if let Some(page) = page {
                    pages.ranges.push(Range {
                        from: page.from,
                        to: page.to,
                    });
                    if page.end.is_some() {
                        pages.last = Some(page.to);
                    }
                }
                pages.last.is_some_and(|last| spans(&pages.ranges, last))
            }
        };
        let prior = self.get(&key);
        let kept = hash.is_some_and(|hash| {
            prior.is_some_and(|prior| prior.hash.as_deref() == Some(hash) && prior.whole)
        });
        let next = VisibleFile {
            file: file.to_owned(),
            scope: scope.map(str::to_owned),
            whole: whole || joined || kept,
            hash: hash.map(str::to_owned),
            held: prior.and_then(|prior| prior.held.clone()),
        };
        self.set(key, next);
    }

    fn held(&mut self, file: &str, scope: Option<&str>, tags: &[String]) {
        let key = file_key(scope, file);
        let prior = self.get(&key);
        let mut all = prior
            .and_then(|prior| prior.held.clone())
            .unwrap_or_default();
        for tag in tags {
            if !all.contains(tag) {
                all.push(tag.clone());
            }
        }
        let next = match prior {
            Some(prior) => VisibleFile {
                file: prior.file.clone(),
                scope: prior.scope.clone().or_else(|| scope.map(str::to_owned)),
                whole: prior.whole,
                hash: prior.hash.clone(),
                held: Some(all),
            },
            None => VisibleFile {
                file: file.to_owned(),
                scope: scope.map(str::to_owned),
                whole: false,
                hash: None,
                held: Some(all),
            },
        };
        self.set(key, next);
    }
}

/// The files in view: each whole or in part, with its hash and the tags of calls held on it.
/// Pages of one unchanged hash add up: from line 1 through the last line they make the file whole.
///
/// A write takes its files out of view, then puts back what it says the model now sees. One that failed puts nothing back.
pub fn visible_files_of(
    runs: &[HistoryRun],
    elided: &HashSet<String>,
    restored: &[HistoryRead],
) -> Vec<VisibleFile> {
    let mut visible = InView::default();
    for read in restored {
        if let (false, Some(CallEffect::Read(effect))) = (read.is_error, &read.effect) {
            visible.seen(
                &effect.file,
                effect.scope.as_deref(),
                effect.whole == Some(true),
                effect.hash.as_deref(),
                Some(effect),
            );
        }
    }
    for run in runs {
        for step in &run.steps {
            for call in calls_of(step) {
                let Some(effect) = &call.effect else {
                    continue;
                };
                if elided.contains(&call_key(&step.id, call.index)) {
                    continue;
                }
                match effect {
                    CallEffect::Held(held) => {
                        visible.held(&held.file, held.scope.as_deref(), &held.tags);
                    }
                    CallEffect::Read(read) if !call.is_error => visible.seen(
                        &read.file,
                        read.scope.as_deref(),
                        read.whole == Some(true),
                        read.hash.as_deref(),
                        Some(read),
                    ),
                    CallEffect::Written(written) => {
                        let scope = written.scope.as_deref();
                        for file in &written.files {
                            let key = file_key(scope, file);
                            let tags = visible.get(&key).and_then(|held| held.held.clone());
                            visible.delete(&key);
                            if let Some(tags) = tags {
                                visible.set(
                                    key,
                                    VisibleFile {
                                        file: file.clone(),
                                        scope: scope.map(str::to_owned),
                                        whole: false,
                                        hash: None,
                                        held: Some(tags),
                                    },
                                );
                            }
                            let view = written
                                .views
                                .as_deref()
                                .filter(|_| !call.is_error)
                                .and_then(|views| views.iter().find(|view| view.file == *file));
                            if let Some(view) = view {
                                visible.seen(file, scope, view.whole, Some(&view.hash), None);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    visible.files.into_iter().map(|(_, file)| file).collect()
}
