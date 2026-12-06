//! Eight filesystem tools.

use std::sync::Arc;

use nyaaai_contract::json::Value;
use nyaaai_contract::number::number_text;
use nyaaai_contract::order::compare_text;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::files::{
    CreateFileInput, DeleteFileInput, EditFileInput, FindFilesInput, FindFilesOutput, GrepInput,
    GrepMatch, GrepOutput, ListFolderInput, ListFolderOutput, ListedEntry, ListedKind, PageLines,
    ReadFileInput, ReadFileOutput, WriteFileInput, WrittenOutput,
};
use nyaaai_contract::shapes::thread::{
    CallEffect, CallEffectRead, CallEffectResource, CallEffectWritten, CallEffectWrittenViewsItem,
    CallStatus,
};
use nyaaai_contract::shapes::tool::{ToolFailure, ToolOutcome};
use nyaaai_contract::text::text_length;
use nyaaai_contract::time::Scheduler;
use nyaaai_process::folder::{EntryKind, Folder, FolderFault};
use nyaaai_process::locks::PathLocks;
use nyaaai_process::paths::Unresolved;

use super::commit::{CommitPorts, Committed, FileAct, Unlanded, commit, fault_refusal};
use super::grep::{GrepMode, GrepPorts, GrepScan, grep, line_finder};
use super::listings;
use super::page::{Page, READ_LINES, fitted_page, page_span, paged, shows};
use super::refusals;
use super::rules::{EditAsk, exact_edit, removal, whole_write};
use super::seen::SeenRead;
use super::text::{MAX_FILE_BYTES, readable, visible_hash};
use super::walk::{
    Classify, FileClass, Ignored, WalkOptions, WalkPorts, classes_of, find, names_git, walk,
};
use crate::prompts::{
    FILES_CREATE_FILE, FILES_DELETE_FILE, FILES_EDIT_FILE, FILES_FIND_FILES, FILES_GREP,
    FILES_LIST_FOLDER, FILES_READ_FILE, FILES_WRITE_FILE, file_page_cut,
};
use crate::tools::declare::{READER, RESTORED, WRITER, pack_table};
use crate::tools::render::rendered;
use crate::tools::tool::{Invocation, Ran, Thrown, Tool};

////////////////////////////////
//  Interfaces & Types

/// Absent caps default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FilesCaps {
    /// Oversize refusal; grep skips.
    pub file_bytes: Option<usize>,
    /// Walk entry cap.
    pub walk_entries: Option<usize>,
    /// Find result cap.
    pub found_files: Option<usize>,
    /// List entry cap.
    pub listed_entries: Option<usize>,
    /// Grep byte cap.
    pub grep_bytes: Option<usize>,
    /// Grep time cap.
    pub grep_ms: Option<i64>,
}

/// Model-visible files.
pub type SeenPort<C> = Arc<dyn Fn(&C) -> Arc<dyn SeenRead> + Send + Sync>;

/// Optional effect scope.
pub type ScopePort<C> = Arc<dyn Fn(&C) -> Option<String> + Send + Sync>;

/// Host-context pack ports.
#[derive(Clone)]
pub struct FilesPorts<C> {
    pub folder: Arc<dyn Folder>,
    /// Process lock default.
    pub locks: Option<PathLocks>,
    pub seen: SeenPort<C>,
    pub scope: Option<ScopePort<C>>,
    /// Paths a walk skips.
    pub ignored: Option<Ignored>,
    /// Unclassified files redact; none means `Plain`.
    pub classify: Option<Classify>,
    pub caps: FilesCaps,
    pub scheduler: Arc<dyn Scheduler>,
}

struct Pack<C> {
    ports: FilesPorts<C>,
    file_bytes: usize,
    commit_ports: CommitPorts,
    walk_ports: WalkPorts,
}

////////////////////////////////
//  Constants

pub const LIST_ENTRIES: usize = 1000;

/// Extra input bytes.
const INPUT_OVERHEAD: usize = 64 * 1024;

pack_table! {
    /// Tool listings.
    pub struct FilesDescriptors;
    static FILES_DESCRIPTORS;
    fn files_tools(Pack);
    listings listings;
    read_file => read_file(ReadFileInput), FILES_READ_FILE, RESTORED;
    list_folder => list_folder(ListFolderInput), FILES_LIST_FOLDER, RESTORED;
    find_files => find_files(FindFilesInput), FILES_FIND_FILES, READER;
    grep => grep_files(GrepInput), FILES_GREP, READER;
    write_file => write_file(WriteFileInput), FILES_WRITE_FILE, WRITER;
    edit_file => edit_file(EditFileInput), FILES_EDIT_FILE, WRITER;
    create_file => create_file(CreateFileInput), FILES_CREATE_FILE, WRITER;
    delete_file => delete_file(DeleteFileInput), FILES_DELETE_FILE, WRITER;
}

////////////////////////////////
//  Functions & Helpers

/// Input cap: file cap plus overhead.
pub fn files_input_bytes(file_bytes: Option<usize>) -> usize {
    file_bytes.unwrap_or(MAX_FILE_BYTES) + INPUT_OVERHEAD
}

/// Model-facing path refusals.
fn unresolved(raw: &str, why: Unresolved) -> ToolFailure {
    match why {
        Unresolved::NoRoot => refusals::missing(raw),
        Unresolved::Unreadable => refusals::io_failed(raw, why.as_str()),
        _ => refusals::outside_root(raw),
    }
}

fn refused(error: ToolFailure) -> Ran {
    Ran::Failure {
        error,
        effect: None,
        slots: None,
    }
}

fn answered(value: Value, effect: Option<CallEffect>) -> Ran {
    Ran::Value {
        value,
        effect,
        note: None,
        slots: None,
    }
}

fn counted(value: usize) -> String {
    number_text(value as f64)
}

/// Partial writes remove files from view.
fn landed(file: &str, committed: Committed, scope: Option<String>) -> Ran {
    let written = |views| {
        Some(CallEffect::Written(CallEffectWritten {
            files: vec![file.to_owned()],
            views,
            scope,
        }))
    };
    match committed {
        Ok(landed) => {
            let views = landed.view.map(|view| {
                vec![CallEffectWrittenViewsItem {
                    file: file.to_owned(),
                    hash: view.hash,
                    whole: view.whole,
                }]
            });
            let value = WrittenOutput {
                file: file.to_owned(),
            };
            answered(value.encode(), written(views))
        }
        Err(Unlanded {
            error,
            touched: true,
        }) => Ran::Failure {
            error,
            effect: written(None),
            slots: None,
        },
        Err(Unlanded { error, .. }) => refused(error),
    }
}

impl<C: Clone + Send + Sync + 'static> Pack<C> {
    fn resolved(&self, raw: &str) -> Result<String, ToolFailure> {
        self.ports
            .folder
            .resolve(raw)
            .map_err(|why| unresolved(raw, why))
    }

    /// Refuses sealed paths first; names `raw`, not a link's target.
    async fn sealed(&self, real: &str, raw: &str) -> Option<ToolFailure> {
        let classes = classes_of(self.ports.classify.as_ref(), &[real.to_owned()]).await;
        (classes.of(real) != FileClass::Plain).then(|| refusals::secret_file(raw))
    }

    /// Resolved, unsealed path.
    async fn opened(&self, raw: &str) -> Result<String, ToolFailure> {
        let real = self.resolved(raw)?;
        match self.sealed(&real, raw).await {
            Some(error) => Err(error),
            None => Ok(real),
        }
    }

    fn scope(&self, context: &C) -> Option<String> {
        self.ports.scope.as_ref().and_then(|scope| scope(context))
    }

    /// Throws when cancelled before landing.
    async fn written(
        &self,
        raw: &str,
        call: &Invocation<C>,
        act: impl FnOnce(String, Arc<dyn SeenRead>, Option<String>) -> FileAct + Send,
    ) -> Result<Ran, Thrown> {
        let real = match self.opened(raw).await {
            Ok(real) => real,
            Err(error) => return Ok(refused(error)),
        };
        let scope = self.scope(&call.context);
        let seen = (self.ports.seen)(&call.context);
        let act = act(real.clone(), seen, scope.clone());
        let committed = commit(&self.commit_ports, act, Some(call.cancel.clone())).await;
        Ok(landed(&real, committed.ok_or("cancelled")?, scope))
    }

    async fn read_file(&self, input: ReadFileInput, call: &Invocation<C>) -> Ran {
        let offset = input.offset.map_or(1, |offset| offset as usize);
        let limit = input.limit.map_or(READ_LINES, |limit| limit as usize);
        let file_bytes = self.file_bytes;
        let real = match self.opened(&input.file).await {
            Ok(real) => real,
            Err(error) => return refused(error),
        };
        let bytes = match self.ports.folder.read(&real, file_bytes) {
            Ok(bytes) => bytes,
            Err(fault) => return refused(fault_refusal(&real, &fault, file_bytes)),
        };
        let text = match readable(&real, &bytes, file_bytes) {
            Ok(text) => text,
            Err(error) => return refused(error),
        };
        let page_value = |page: &Page| {
            let output = ReadFileOutput {
                file: real.clone(),
                text: page.text.clone(),
                lines: PageLines {
                    from: page.lines.from as i64,
                    to: page.lines.to as i64,
                    of: page.lines.of as i64,
                },
            };
            output.encode()
        };
        let note_of = |page: &Page| {
            let (to, of) = (page.lines.to, page.lines.of);
            if to >= offset.saturating_sub(1).saturating_add(limit).min(of) {
                return None;
            }
            Some(file_page_cut(&counted(to), &counted(of), &counted(to + 1)))
        };
        let page = match call.room {
            None => paged(&text.text, offset, limit),
            Some(room) => {
                let mut fits = |page: &Page| {
                    let outcome = ToolOutcome {
                        status: CallStatus::Ok,
                        value: Some(page_value(page)),
                        error: None,
                        effect: None,
                        note: note_of(page),
                        issues: None,
                        slots: None,
                    };
                    text_length(&rendered(&outcome).text) as u64 <= room
                };
                // Each line costs a character.
                let most = limit.min(usize::try_from(room).unwrap_or(usize::MAX).max(1));
                fitted_page(&text.text, offset, most, &mut fits)
            }
        };
        let value = page_value(&page);
        let note = note_of(&page);
        if !shows(&page) {
            return Ran::Value {
                value,
                effect: None,
                note,
                slots: None,
            };
        }
        let effect = CallEffect::Read(CallEffectRead {
            hash: Some(visible_hash(&text.text)),
            scope: self.scope(&call.context),
            ..page_span(real, page.lines)
        });
        Ran::Value {
            value,
            effect: Some(effect),
            note,
            slots: None,
        }
    }

    async fn list_folder(&self, input: ListFolderInput, call: &Invocation<C>) -> Ran {
        let real = match self.resolved(&input.folder) {
            Ok(real) => real,
            Err(error) => return refused(error),
        };
        let max = self.ports.caps.listed_entries.unwrap_or(LIST_ENTRIES);
        let listed = match self.ports.folder.list(&real, max) {
            Ok(listed) => listed,
            Err(fault) => {
                let error = self.sealed(&real, &input.folder).await;
                return refused(
                    error.unwrap_or_else(|| fault_refusal(&real, &fault, self.file_bytes)),
                );
            }
        };
        let at = |name: &str| {
            if real == "." {
                name.to_owned()
            } else {
                format!("{real}/{name}")
            }
        };
        let files: Vec<String> = listed
            .entries
            .iter()
            .filter(|entry| entry.kind == EntryKind::File)
            .map(|entry| at(&entry.name))
            .collect();
        let classes = classes_of(self.ports.classify.as_ref(), &files).await;
        let mut entries = Vec::new();
        for entry in &listed.entries {
            let kind = match entry.kind {
                EntryKind::Other => continue,
                EntryKind::File if classes.of(&at(&entry.name)) == FileClass::Omit => continue,
                EntryKind::File => ListedKind::File,
                EntryKind::Folder => ListedKind::Folder,
                EntryKind::Link => ListedKind::Link,
            };
            let name = entry.name.clone();
            entries.push(ListedEntry { name, kind });
        }
        entries.sort_by(|left, right| compare_text(&left.name, &right.name));
        let scope = self.scope(&call.context).unwrap_or_default();
        let key = format!("folder:{scope}:{real}");
        let value = ListFolderOutput {
            folder: real,
            entries,
            truncated: listed.more.then_some(()),
        };
        answered(
            value.encode(),
            Some(CallEffect::Resource(CallEffectResource { key })),
        )
    }

    async fn find_files(&self, input: FindFilesInput, call: &Invocation<C>) -> Ran {
        let max_files = self.ports.caps.found_files;
        let cancel = Some(call.cancel.clone());
        let found = find(&self.walk_ports, max_files, &input.pattern, ".", cancel).await;
        let value = FindFilesOutput {
            files: found.files,
            truncated: found.truncated.then_some(()),
        };
        answered(value.encode(), None)
    }

    async fn grep_files(&self, input: GrepInput, call: &Invocation<C>) -> Ran {
        let finder = match line_finder(&input.pattern, input.mode.unwrap_or(GrepMode::Text)) {
            Ok(finder) => finder,
            Err(error) => return refused(error),
        };
        let mut under = ".".to_owned();
        let mut files = None;
        if let Some(path) = &input.path {
            let real = match self.resolved(path) {
                Ok(real) => real,
                Err(error) => return refused(error),
            };
            // Classify before reporting faults.
            match self.ports.folder.list(&real, 0) {
                Ok(_) => under = real,
                Err(probe) => {
                    if let Some(error) = self.sealed(&real, path).await {
                        return refused(error);
                    }
                    if probe != FolderFault::NotFolder {
                        return refused(fault_refusal(&real, &probe, self.file_bytes));
                    }
                    files = Some(vec![real]);
                }
            }
        }
        let mut complete = true;
        let files = match files {
            Some(files) => files,
            None => {
                let mut walked = Vec::new();
                let options = WalkOptions {
                    into_git: names_git(&under),
                    cancel: Some(call.cancel.clone()),
                };
                complete = walk(&self.walk_ports, &under, &options, |held| {
                    if !held.sealed {
                        walked.push(held.file);
                    }
                    true
                })
                .await;
                walked
            }
        };
        let caps = self.ports.caps;
        let grep_ports = GrepPorts {
            folder: Arc::clone(&self.ports.folder),
            max_bytes: Some(self.file_bytes),
            max_read_bytes: caps.grep_bytes,
            max_ms: caps.grep_ms,
            scheduler: Arc::clone(&self.ports.scheduler),
        };
        let scan = GrepScan {
            files: &files,
            complete,
            finder: &finder,
            limit: input.limit.map(|limit| limit as usize),
        };
        let answer = grep(&grep_ports, scan, &call.cancel).await;
        let matches = answer
            .matches
            .into_iter()
            .map(|hit| GrepMatch {
                file: hit.file,
                line: hit.line as i64,
                column: hit.column as i64,
                text: hit.text,
            })
            .collect();
        let value = GrepOutput {
            matches,
            truncated: answer.truncated.then_some(()),
            scan_incomplete: answer.scan_incomplete.then_some(()),
        };
        answered(value.encode(), None)
    }

    async fn write_file(&self, input: WriteFileInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let file_bytes = self.file_bytes;
        let text = input.text;
        self.written(&input.file, call, move |real, seen, scope| FileAct::Write {
            file: real.clone(),
            compose: Box::new(move |before| {
                whole_write(
                    &real,
                    &text,
                    before,
                    seen.as_ref(),
                    file_bytes,
                    scope.as_deref(),
                )
            }),
        })
        .await
    }

    async fn edit_file(&self, input: EditFileInput, call: &Invocation<C>) -> Result<Ran, Thrown> {
        let file_bytes = self.file_bytes;
        let (old_text, new_text) = (input.old_text, input.new_text);
        let replace_all = input.replace_all == Some(true);
        self.written(&input.file, call, move |real, seen, scope| {
            let ask = EditAsk {
                file: real.clone(),
                old_text,
                new_text,
                replace_all,
            };
            FileAct::Write {
                file: real,
                compose: Box::new(move |before| {
                    exact_edit(&ask, before, seen.as_ref(), file_bytes, scope.as_deref())
                }),
            }
        })
        .await
    }

    async fn create_file(
        &self,
        input: CreateFileInput,
        call: &Invocation<C>,
    ) -> Result<Ran, Thrown> {
        let text = input.text;
        self.written(&input.file, call, move |real, _, _| FileAct::Create {
            file: real,
            text,
        })
        .await
    }

    async fn delete_file(
        &self,
        input: DeleteFileInput,
        call: &Invocation<C>,
    ) -> Result<Ran, Thrown> {
        self.written(&input.file, call, move |real, seen, scope| {
            FileAct::Delete {
                file: real.clone(),
                check: Box::new(move |before| {
                    removal(&real, before, seen.as_ref(), scope.as_deref())
                }),
            }
        })
        .await
    }
}

pub fn files_pack<C: Clone + Send + Sync + 'static>(ports: FilesPorts<C>) -> Vec<Arc<dyn Tool<C>>> {
    let caps = ports.caps;
    let file_bytes = caps.file_bytes.unwrap_or(MAX_FILE_BYTES);
    let commit_ports = CommitPorts {
        folder: Arc::clone(&ports.folder),
        locks: ports.locks.unwrap_or_default(),
        max_bytes: Some(file_bytes),
    };
    let walk_ports = WalkPorts {
        folder: Arc::clone(&ports.folder),
        ignored: ports.ignored.clone(),
        classify: ports.classify.clone(),
        max_entries: caps.walk_entries,
    };
    files_tools(Arc::new(Pack {
        ports,
        file_bytes,
        commit_ports,
        walk_ports,
    }))
}
