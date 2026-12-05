//! Eight filesystem tools.

use std::sync::{Arc, LazyLock};

use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::{Object, Record, Value, parse_json};
use nyaaai_contract::number::number_text;
use nyaaai_contract::order::compare_text;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::ToolListing;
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
use super::page::{Page, READ_LINES, fitted_page, paged, shows};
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
use crate::tools::render::rendered;
use crate::tools::tool::{Declared, Invocation, Ran, Thrown, Tool};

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

/// Tool listings.
pub struct FilesDescriptors {
    pub read_file: Declared,
    pub list_folder: Declared,
    pub find_files: Declared,
    pub grep: Declared,
    pub write_file: Declared,
    pub edit_file: Declared,
    pub create_file: Declared,
    pub delete_file: Declared,
}

#[derive(Debug, Clone, Copy, Default)]
struct Traits {
    read_only: bool,
    concurrent: bool,
    restores: bool,
}

struct Pack<C> {
    ports: FilesPorts<C>,
    file_bytes: usize,
    commit_ports: CommitPorts,
    walk_ports: WalkPorts,
}

type Handler<C> = fn(Arc<Pack<C>>, Value, Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>>;

struct FileTool<C> {
    descriptor: &'static Declared,
    pack: Arc<Pack<C>>,
    handler: Handler<C>,
}

////////////////////////////////
//  Constants

pub const LIST_ENTRIES: usize = 1000;

/// Extra input bytes.
const INPUT_OVERHEAD: usize = 64 * 1024;

const READER: Traits = Traits {
    read_only: true,
    concurrent: true,
    restores: false,
};

const RESTORED: Traits = Traits {
    read_only: true,
    concurrent: true,
    restores: true,
};

const WRITER: Traits = Traits {
    read_only: false,
    concurrent: false,
    restores: false,
};

const FILE_PATH: &str = r#"{"type":"string","minLength":1}"#;

const LINE_NUMBER: &str = r#"{"type":"integer","minimum":1,"maximum":9007199254740991}"#;

const OUT_INTEGER: &str =
    r#"{"type":"integer","minimum":-9007199254740991,"maximum":9007199254740991}"#;

const TRUNCATED: &str = r#"{"type":"boolean","const":true}"#;

pub static FILES_DESCRIPTORS: LazyLock<FilesDescriptors> = LazyLock::new(|| {
    let read_lines = number_text(READ_LINES as f64);
    let limit = format!("Line count. Default {read_lines}.");
    let field_texts: [(&str, &str); 7] = [
        ("file", "File path."),
        ("folder", "Folder path."),
        ("offset", "First line, from 1."),
        ("limit", &limit),
        ("pattern", "Name or glob."),
        ("oldText", "Exact text to replace."),
        ("replaceAll", "Replace every match."),
    ];
    let grep_texts: [(&str, &str); 4] = [
        (
            "pattern",
            "Case-sensitive substring, or a `/pattern/flags` regex with `mode: \"regex\"`.",
        ),
        ("mode", "How `pattern` reads. Default `text`."),
        (
            "path",
            "File or folder path, such as src/tools or src/tools/tool.ts.",
        ),
        ("limit", "Matches shown. Default 50."),
    ];
    let written = r#"{"type":"object","properties":{"file":{"type":"string"}},"required":["file"],"additionalProperties":false}"#;
    let path_and_text = format!(
        r#"{{"type":"object","properties":{{"file":{FILE_PATH},"text":{{"type":"string"}}}},"required":["file","text"]}}"#
    );
    FilesDescriptors {
        read_file: declared(
            "read_file",
            FILES_READ_FILE,
            &format!(
                r#"{{"type":"object","properties":{{"file":{FILE_PATH},"offset":{LINE_NUMBER},"limit":{LINE_NUMBER}}},"required":["file"]}}"#
            ),
            &format!(
                r#"{{"type":"object","properties":{{"file":{{"type":"string"}},"text":{{"type":"string"}},"lines":{{"type":"object","properties":{{"from":{OUT_INTEGER},"to":{OUT_INTEGER},"of":{OUT_INTEGER}}},"required":["from","to","of"],"additionalProperties":false}}}},"required":["file","text","lines"],"additionalProperties":false}}"#
            ),
            &field_texts,
            RESTORED,
        ),
        list_folder: declared(
            "list_folder",
            FILES_LIST_FOLDER,
            &format!(
                r#"{{"type":"object","properties":{{"folder":{FILE_PATH}}},"required":["folder"]}}"#
            ),
            &format!(
                r#"{{"type":"object","properties":{{"folder":{{"type":"string"}},"entries":{{"type":"array","items":{{"type":"object","properties":{{"name":{{"type":"string"}},"kind":{{"type":"string","enum":["file","folder","link"]}}}},"required":["name","kind"],"additionalProperties":false}}}},"truncated":{TRUNCATED}}},"required":["folder","entries"],"additionalProperties":false}}"#
            ),
            &field_texts,
            RESTORED,
        ),
        find_files: declared(
            "find_files",
            FILES_FIND_FILES,
            r#"{"type":"object","properties":{"pattern":{"type":"string","minLength":1,"maxLength":256}},"required":["pattern"]}"#,
            &format!(
                r#"{{"type":"object","properties":{{"files":{{"type":"array","items":{{"type":"string"}}}},"truncated":{TRUNCATED}}},"required":["files"],"additionalProperties":false}}"#
            ),
            &field_texts,
            READER,
        ),
        grep: declared(
            "grep",
            FILES_GREP,
            &format!(
                r#"{{"type":"object","properties":{{"pattern":{{"type":"string","minLength":1,"maxLength":2000}},"mode":{{"type":"string","enum":["text","regex"]}},"path":{FILE_PATH},"limit":{{"type":"integer","minimum":1,"maximum":200}}}},"required":["pattern"]}}"#
            ),
            &format!(
                r#"{{"type":"object","properties":{{"matches":{{"type":"array","items":{{"type":"object","properties":{{"file":{{"type":"string"}},"line":{OUT_INTEGER},"column":{OUT_INTEGER},"text":{{"type":"string"}}}},"required":["file","line","column","text"],"additionalProperties":false}}}},"truncated":{TRUNCATED},"scanIncomplete":{TRUNCATED}}},"required":["matches"],"additionalProperties":false}}"#
            ),
            &grep_texts,
            READER,
        ),
        write_file: declared(
            "write_file",
            FILES_WRITE_FILE,
            &path_and_text,
            written,
            &field_texts,
            WRITER,
        ),
        edit_file: declared(
            "edit_file",
            FILES_EDIT_FILE,
            &format!(
                r#"{{"type":"object","properties":{{"file":{FILE_PATH},"oldText":{{"type":"string","minLength":1}},"newText":{{"type":"string"}},"replaceAll":{{"type":"boolean"}}}},"required":["file","oldText","newText"]}}"#
            ),
            written,
            &field_texts,
            WRITER,
        ),
        create_file: declared(
            "create_file",
            FILES_CREATE_FILE,
            &path_and_text,
            written,
            &field_texts,
            WRITER,
        ),
        delete_file: declared(
            "delete_file",
            FILES_DELETE_FILE,
            &format!(
                r#"{{"type":"object","properties":{{"file":{FILE_PATH}}},"required":["file"]}}"#
            ),
            written,
            &field_texts,
            WRITER,
        ),
    }
});

////////////////////////////////
//  Functions & Helpers

fn schema(text: &str) -> Object {
    match parse_json(text) {
        Some(Value::Object(object)) => object,
        _ => panic!("a files schema is a JSON object"),
    }
}

/// Adds supplied property descriptions.
fn described(mut schema: Object, texts: &[(&str, &str)]) -> Object {
    let Some(Value::Object(properties)) = schema.get("properties") else {
        return schema;
    };
    let mut held = Record::new();
    for (name, property) in properties.iter() {
        let text = texts.iter().find(|(field, _)| *field == name);
        let property = match (text, property) {
            (Some((_, text)), Value::Object(object)) => {
                let mut object = object.clone();
                object.insert("description", Value::from(*text));
                Value::Object(object)
            }
            _ => property.clone(),
        };
        held.insert(name, property);
    }
    schema.insert("properties", Value::Object(held));
    schema
}

fn declared(
    name: &str,
    description: &str,
    input: &str,
    output: &str,
    texts: &[(&str, &str)],
    traits: Traits,
) -> Declared {
    Declared {
        listing: ToolListing {
            name: name.to_owned(),
            description: description.to_owned(),
            input_schema: described(schema(input), texts),
            concurrent: traits.concurrent.then_some(()),
            parks: None,
            restores: traits.restores.then_some(()),
            pinned: None,
            searches: None,
            reloads: None,
        },
        output_schema: schema(output),
        read_only: traits.read_only.then_some(()),
        slots: None,
    }
}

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

fn decoded<T: Shape>(input: &Value) -> Result<T, Thrown> {
    T::decode(input).map_err(|refusal| refusal.to_string().into())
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
        let lines = page.lines;
        let effect = CallEffect::Read(CallEffectRead {
            file: real,
            from: lines.from as f64,
            to: lines.to as f64,
            whole: Some(lines.of == 0 || (lines.from == 1 && lines.to == lines.of)),
            end: (lines.to == lines.of && lines.of > 0).then_some(()),
            hash: Some(visible_hash(&text.text)),
            scope: self.scope(&call.context),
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

impl<C: Clone + Send + Sync + 'static> Tool<C> for FileTool<C> {
    fn descriptor(&self) -> &Declared {
        self.descriptor
    }

    fn run(&self, input: Value, call: Invocation<C>) -> BoxFuture<'static, Result<Ran, Thrown>> {
        (self.handler)(Arc::clone(&self.pack), input, call)
    }
}

macro_rules! handler {
    ($name:ident, $input:ty) => {
        handler!(@ $name, $input, Ok);
    };
    (throws $name:ident, $input:ty) => {
        handler!(@ $name, $input, std::convert::identity);
    };
    (@ $name:ident, $input:ty, $then:expr) => {
        fn $name<C: Clone + Send + Sync + 'static>(
            pack: Arc<Pack<C>>,
            input: Value,
            call: Invocation<C>,
        ) -> BoxFuture<'static, Result<Ran, Thrown>> {
            Box::pin(async move {
                let input = decoded::<$input>(&input)?;
                $then(pack.$name(input, &call).await)
            })
        }
    };
}

handler!(read_file, ReadFileInput);
handler!(list_folder, ListFolderInput);
handler!(find_files, FindFilesInput);
handler!(grep_files, GrepInput);
handler!(throws write_file, WriteFileInput);
handler!(throws edit_file, EditFileInput);
handler!(throws create_file, CreateFileInput);
handler!(throws delete_file, DeleteFileInput);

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
    let pack = Arc::new(Pack {
        ports,
        file_bytes,
        commit_ports,
        walk_ports,
    });
    let descriptors = &*FILES_DESCRIPTORS;
    let tools: [(&'static Declared, Handler<C>); 8] = [
        (&descriptors.read_file, read_file),
        (&descriptors.list_folder, list_folder),
        (&descriptors.find_files, find_files),
        (&descriptors.grep, grep_files),
        (&descriptors.write_file, write_file),
        (&descriptors.edit_file, edit_file),
        (&descriptors.create_file, create_file),
        (&descriptors.delete_file, delete_file),
    ];
    tools
        .into_iter()
        .map(|(descriptor, handler)| {
            let tool = FileTool {
                descriptor,
                pack: Arc::clone(&pack),
                handler,
            };
            Arc::new(tool) as Arc<dyn Tool<C>>
        })
        .collect()
}
