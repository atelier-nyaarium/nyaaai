//! What the calls of a folded history touched.

use std::collections::{HashMap, HashSet};

use nyaaai_contract::shapes::history::{
    HistoryCall, HistoryPart, HistoryRead, HistoryRun, HistoryStep, VisibleFile,
};
use nyaaai_contract::shapes::thread::CallEffect;
use nyaaai_contract::text::text_length;

use super::entries::call_key;
use crate::prompts::RESULT_ELIDED;

/// A read line range.
struct Range {
    from: f64,
    to: f64,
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
/// A failed call and an elided one count for nothing.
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
                if call.is_error {
                    continue;
                }
                let read = match &call.effect {
                    Some(CallEffect::Written(effect)) => {
                        for file in &effect.files {
                            written.insert(file_key(effect.scope.as_deref(), file));
                        }
                        continue;
                    }
                    Some(CallEffect::Read(read)) => read,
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

/// Files by key, in insertion order.
#[derive(Default)]
struct InView {
    files: Vec<(String, VisibleFile)>,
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

    fn delete(&mut self, key: &str) {
        self.files.retain(|(held, _)| held != key);
    }

    fn seen(&mut self, file: &str, scope: Option<&str>, whole: bool, hash: Option<&str>) {
        let key = file_key(scope, file);
        let prior = self.get(&key);
        let kept = hash.is_some_and(|hash| {
            prior.is_some_and(|prior| prior.hash.as_deref() == Some(hash) && prior.whole)
        });
        let next = VisibleFile {
            file: file.to_owned(),
            scope: scope.map(str::to_owned),
            whole: whole || kept,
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
///
/// A write takes its files out of view, then puts back what it says the model now sees.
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
                if let CallEffect::Held(held) = effect {
                    visible.held(&held.file, held.scope.as_deref(), &held.tags);
                    continue;
                }
                if call.is_error {
                    continue;
                }
                match effect {
                    CallEffect::Read(read) => visible.seen(
                        &read.file,
                        read.scope.as_deref(),
                        read.whole == Some(true),
                        read.hash.as_deref(),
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
                                .and_then(|views| views.iter().find(|view| view.file == *file));
                            if let Some(view) = view {
                                visible.seen(file, scope, view.whole, Some(&view.hash));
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
