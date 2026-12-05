//! Walks without opening files.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::order::compare_text;
use nyaaai_process::folder::{EntryKind, Folder};

use super::glob::name_matcher;

////////////////////////////////
//  Interfaces & Types

/// Consumer file class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileClass {
    /// Readable, listable, searchable, writable.
    Plain,
    /// Named, never opened.
    Redact,
    /// Not named either.
    Omit,
}

/// Paths to skip; a skipped folder is not entered.
pub type Ignored = Arc<dyn Fn(Vec<String>) -> BoxFuture<'static, HashSet<String>> + Send + Sync>;

/// Unclassified files are redacted.
pub type Classify =
    Arc<dyn Fn(Vec<String>) -> BoxFuture<'static, HashMap<String, FileClass>> + Send + Sync>;

#[derive(Clone)]
pub struct WalkPorts {
    pub folder: Arc<dyn Folder>,
    pub ignored: Option<Ignored>,
    /// No classifier: `Plain`.
    pub classify: Option<Classify>,
    /// Entry cap: `WALK_ENTRIES`.
    pub max_entries: Option<usize>,
}

#[derive(Clone, Default)]
pub struct WalkOptions {
    /// Enters `.git` folders.
    pub into_git: bool,
    pub cancel: Option<CancelToken>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walked {
    /// Resolved root-relative path.
    pub file: String,
    /// `Redact`: named, never opened.
    pub sealed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<String>,
    /// More matches or incomplete.
    pub truncated: bool,
}

/// File class map.
#[derive(Debug, Clone)]
pub struct Classes(Option<HashMap<String, FileClass>>);

////////////////////////////////
//  Constants

pub const WALK_ENTRIES: usize = 50_000;

/// Find result cap.
pub const FIND_FILES: usize = 200;

const NEVER_ENTERED: [&str; 1] = ["node_modules"];

const GIT: &str = ".git";

////////////////////////////////
//  Functions & Helpers

fn joined(folder: &str, name: &str) -> String {
    if folder == "." {
        name.to_owned()
    } else {
        format!("{folder}/{name}")
    }
}

/// Enables `.git` traversal.
pub fn names_git(path: &str) -> bool {
    path.split('/').any(|part| part == GIT)
}

impl Classes {
    pub fn of(&self, file: &str) -> FileClass {
        match &self.0 {
            None => FileClass::Plain,
            Some(classes) => classes.get(file).copied().unwrap_or(FileClass::Redact),
        }
    }
}

pub async fn classes_of(classify: Option<&Classify>, files: &[String]) -> Classes {
    match classify {
        Some(classify) if !files.is_empty() => Classes(Some(classify(files.to_vec()).await)),
        _ => Classes(None),
    }
}

/// Visits breadth-first, sorting per folder; skips links and `node_modules`; `.git` opt-in; stops on cap, cancel, or visitor false.
pub async fn walk(
    ports: &WalkPorts,
    under: &str,
    options: &WalkOptions,
    mut visit: impl FnMut(Walked) -> bool + Send,
) -> bool {
    let max = ports.max_entries.unwrap_or(WALK_ENTRIES);
    let mut entries = 0;
    let mut complete = true;
    let mut level = vec![under.to_owned()];
    while !level.is_empty() && complete {
        let mut folders = Vec::new();
        let mut files = Vec::new();
        for folder in &level {
            if options
                .cancel
                .as_ref()
                .is_some_and(CancelToken::is_cancelled)
            {
                return false;
            }
            // May vanish or become a link after listing.
            let Ok(mut listed) = ports.folder.list(folder, max.saturating_sub(entries)) else {
                continue;
            };
            entries += listed.entries.len();
            listed
                .entries
                .sort_by(|left, right| compare_text(&left.name, &right.name));
            for entry in &listed.entries {
                let at = joined(folder, &entry.name);
                match entry.kind {
                    EntryKind::File => files.push(at),
                    EntryKind::Folder if NEVER_ENTERED.contains(&entry.name.as_str()) => {}
                    EntryKind::Folder if entry.name != GIT || options.into_git => folders.push(at),
                    _ => {}
                }
            }
            if listed.more {
                complete = false;
                break;
            }
        }
        let out = match &ports.ignored {
            Some(ignored) if !(folders.is_empty() && files.is_empty()) => {
                let named = folders.iter().chain(&files).cloned().collect();
                ignored(named).await
            }
            _ => HashSet::new(),
        };
        let kept: Vec<String> = files
            .into_iter()
            .filter(|file| !out.contains(file))
            .collect();
        let classes = classes_of(ports.classify.as_ref(), &kept).await;
        for file in kept {
            let held = classes.of(&file);
            if held == FileClass::Omit {
                continue;
            }
            let sealed = held == FileClass::Redact;
            if !visit(Walked { file, sealed }) {
                return complete;
            }
        }
        level = folders
            .into_iter()
            .filter(|folder| !out.contains(folder))
            .collect();
    }
    complete
}

/// Includes redacted files; `.git` patterns enter it.
pub async fn find(
    ports: &WalkPorts,
    max_files: Option<usize>,
    pattern: &str,
    under: &str,
    cancel: Option<CancelToken>,
) -> Found {
    let matcher = name_matcher(pattern);
    let max = max_files.unwrap_or(FIND_FILES);
    let mut files = Vec::new();
    let mut full = false;
    let options = WalkOptions {
        into_git: names_git(pattern),
        cancel,
    };
    let complete = walk(ports, under, &options, |walked| {
        if !matcher.matches(&walked.file) {
            return true;
        }
        full = files.len() == max;
        if !full {
            files.push(walked.file);
        }
        !full
    })
    .await;
    Found {
        files,
        truncated: full || !complete,
    }
}
