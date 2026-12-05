//! Per-run file views.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use nyaaai_contract::shapes::history::VisibleFile;
use nyaaai_contract::shapes::thread::CallEffect;

use super::text::visible_hash;

////////////////////////////////
//  Interfaces & Types

/// Queries recorded file views.
pub trait SeenRead: Send + Sync {
    /// File has a view.
    fn read(&self, file: &str, scope: Option<&str>) -> bool;
    /// View matches text.
    fn current(&self, file: &str, text: &str, scope: Option<&str>) -> bool;
    /// All lines are visible.
    fn whole(&self, file: &str, scope: Option<&str>) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenView {
    pub hash: String,
    pub whole: bool,
}

/// Run views and tags.
#[derive(Debug, Clone, Default)]
pub struct SeenFiles {
    views: HashMap<String, SeenView>,
    held: HashMap<String, HashMap<String, bool>>,
}

////////////////////////////////
//  Classes

fn key(file: &str, scope: Option<&str>) -> String {
    match scope {
        Some(scope) => format!("{scope}\0{file}"),
        None => file.to_owned(),
    }
}

impl SeenFiles {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn saw(&mut self, file: &str, text: &str, whole: bool, scope: Option<&str>) {
        let view = SeenView {
            hash: visible_hash(text),
            whole,
        };
        self.views.insert(key(file, scope), view);
    }

    pub fn forget(&mut self, file: &str, scope: Option<&str>) {
        self.views.remove(&key(file, scope));
    }

    pub fn view(&self, file: &str, scope: Option<&str>) -> Option<&SeenView> {
        self.views.get(&key(file, scope))
    }

    /// Model saw this tag.
    pub fn confirmed(&self, file: &str, tag: &str) -> bool {
        self.held
            .get(file)
            .and_then(|tags| tags.get(tag))
            .copied()
            .unwrap_or(false)
    }

    /// Visibility is permanent.
    pub fn bounced(&mut self, file: &str, tag: &str, visible: bool) {
        let tags = self.held.entry(file.to_owned()).or_default();
        let was = tags.get(tag).copied().unwrap_or(false);
        tags.insert(tag.to_owned(), visible || was);
    }

    pub fn fork(&self) -> Self {
        self.clone()
    }

    /// Replaces all state from the engine fold.
    pub fn reconcile(&mut self, visible: &[VisibleFile]) {
        self.views.clear();
        self.held.clear();
        for held in visible {
            if let Some(hash) = &held.hash {
                let view = SeenView {
                    hash: hash.clone(),
                    whole: held.whole,
                };
                self.views
                    .insert(key(&held.file, held.scope.as_deref()), view);
            }
            for tag in held.held.iter().flatten() {
                self.bounced(&held.file, tag, true);
            }
        }
    }

    /// One effect between reconciles.
    pub fn record(&mut self, effect: Option<&CallEffect>, ok: bool) {
        match effect {
            Some(CallEffect::Held(held)) => {
                for tag in &held.tags {
                    self.bounced(&held.file, tag, true);
                }
            }
            Some(CallEffect::Read(read)) if ok => {
                let key = key(&read.file, read.scope.as_deref());
                let Some(hash) = &read.hash else {
                    self.views.remove(&key);
                    return;
                };
                let prior = self.views.get(&key);
                let kept = prior.is_some_and(|prior| prior.hash == *hash && prior.whole);
                let whole = read.whole == Some(true) || kept;
                let view = SeenView {
                    hash: hash.clone(),
                    whole,
                };
                self.views.insert(key, view);
            }
            Some(CallEffect::Written(written)) => {
                for file in &written.files {
                    let key = key(file, written.scope.as_deref());
                    let view = written
                        .views
                        .iter()
                        .flatten()
                        .find(|held| ok && held.file == *file);
                    match view {
                        Some(view) => {
                            let view = SeenView {
                                hash: view.hash.clone(),
                                whole: view.whole,
                            };
                            self.views.insert(key, view);
                        }
                        None => {
                            self.views.remove(&key);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl SeenRead for SeenFiles {
    fn read(&self, file: &str, scope: Option<&str>) -> bool {
        self.views.contains_key(&key(file, scope))
    }

    fn current(&self, file: &str, text: &str, scope: Option<&str>) -> bool {
        self.view(file, scope)
            .is_some_and(|view| view.hash == visible_hash(text))
    }

    fn whole(&self, file: &str, scope: Option<&str>) -> bool {
        self.view(file, scope).is_some_and(|view| view.whole)
    }
}

impl SeenRead for Mutex<SeenFiles> {
    fn read(&self, file: &str, scope: Option<&str>) -> bool {
        self.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .read(file, scope)
    }

    fn current(&self, file: &str, text: &str, scope: Option<&str>) -> bool {
        self.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .current(file, text, scope)
    }

    fn whole(&self, file: &str, scope: Option<&str>) -> bool {
        self.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .whole(file, scope)
    }
}
