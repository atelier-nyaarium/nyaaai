//! Files pack cases.

use std::collections::{HashMap, HashSet};
use std::future::{Future, ready};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};

use nyaaai_agentic::files::commit::{CommitPorts, FileAct, commit as commit_act};
use nyaaai_agentic::files::glob::{glob_matcher, name_matcher};
use nyaaai_agentic::files::pack::{FilesCaps, FilesPorts, files_input_bytes, files_pack};
use nyaaai_agentic::files::page::{paged, shows};
use nyaaai_agentic::files::refusals;
use nyaaai_agentic::files::rules::RuledImage;
use nyaaai_agentic::files::seen::{SeenFiles, SeenRead, SeenView};
use nyaaai_agentic::files::text::{
    ABSENT, Image, LineEnding, MAX_FILE_BYTES, Mixed, decode as decode_text, encode, image_of,
    line_ending_of, lines_of, readable, visible_hash,
};
use nyaaai_agentic::files::walk::{Classify, FileClass, Ignored};
use nyaaai_contract::base64::{base64_decode, base64_encode};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::json::Record;
use nyaaai_contract::sha256::sha256_hex;
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::shapes::tool::ToolOutcome;
use nyaaai_contract::time::SystemScheduler;
use nyaaai_process::folder::{Folder, disk_folder};
use nyaaai_process::locks::PathLocks;
use nyaaai_testkit::cases::{CaseContext, Outcome, block_on, failed, runtime};
use nyaaai_testkit::tree::{dumped, plant};

use super::shapes::FilesCaps as CaseCaps;
use super::shapes::*;
use super::tool_host::{PackCall, PackRun, mounted_pack, pack_descriptors};

////////////////////////////////
//  Constants

const CASE_FILE: &str = "a.txt";

////////////////////////////////
//  Functions & Helpers

fn ending(eol: Result<Option<LineEnding>, Mixed>) -> FilesEnding {
    match eol {
        Err(Mixed) => FilesEnding::Mixed,
        Ok(Some(LineEnding::Crlf)) => FilesEnding::Crlf,
        Ok(Some(LineEnding::Lf)) => FilesEnding::Lf,
        Ok(None) => FilesEnding::None,
    }
}

fn bytes_of(text: &str) -> Outcome<Vec<u8>> {
    base64_decode(text).ok_or_else(|| "not base64".to_owned())
}

fn cap(max: Option<u64>) -> usize {
    max.map_or(MAX_FILE_BYTES, |max| max as usize)
}

fn refused(code: String) -> FilesRefused {
    FilesRefused { code }
}

fn mounted_at(root: &Path, under: Option<&str>) -> PathBuf {
    under.map_or_else(|| root.to_owned(), |under| root.join(under))
}

fn folder_at(root: &Path) -> Outcome<Arc<dyn Folder>> {
    let folder = disk_folder(root).map_err(failed)?;
    Ok(Arc::new(folder))
}

/// Writes require an existing file; reports prior text.
fn act_of(act: &FilesAct, saw: Arc<Mutex<Option<String>>>) -> FileAct {
    let file = act.file.clone();
    let text = act.text.clone().unwrap_or_default();
    let record = move |before: &Image| {
        if let Image::Present(present) = before {
            *saw.lock().unwrap_or_else(PoisonError::into_inner) = Some(present.text.clone());
        }
    };
    match act.kind {
        FilesActKind::Create => FileAct::Create { file, text },
        FilesActKind::Delete => FileAct::Delete {
            file: file.clone(),
            check: Box::new(move |before| {
                record(before);
                (!before.exists()).then(|| refusals::missing(&file))
            }),
        },
        FilesActKind::Write => FileAct::Write {
            file: file.clone(),
            compose: Box::new(move |before| {
                record(before);
                if !before.exists() {
                    return Err(refusals::missing(&file));
                }
                let image = image_of(&file, &text, before, MAX_FILE_BYTES)?;
                let view = SeenView {
                    hash: visible_hash(&image.text),
                    whole: true,
                };
                Ok(RuledImage { image, view })
            }),
        },
    }
}

/// Each input is base64.
pub fn sha256(input: FilesSha256Input) -> Outcome<FilesSha256Result> {
    let hashes = input
        .inputs
        .iter()
        .map(|held| bytes_of(held).map(|bytes| sha256_hex(&bytes)))
        .collect::<Outcome<_>>()?;
    Ok(FilesSha256Result { hashes })
}

/// Absent `base64` means missing.
pub fn decode(input: FilesDecodeInput) -> Outcome<FilesDecodeResult> {
    let mut results = Vec::new();
    for held in input.files {
        let bytes = held.base64.as_deref().map(bytes_of).transpose()?;
        let max_bytes = cap(held.max_bytes);
        let image = match decode_text(CASE_FILE, bytes.as_deref(), max_bytes) {
            Err(error) => FilesImage::Refused(refused(error.code)),
            Ok(Image::Present(present)) => FilesImage::Image(FilesImageImage {
                hash: present.hash,
                bom: present.bom,
                eol: ending(Ok(present.eol)),
            }),
            Ok(Image::Absent) => FilesImage::Absent(FilesImageAbsent {}),
        };
        let decoded = |read| FilesDecoded {
            read,
            image,
            lines: None,
            ending: None,
            visible_hash: None,
        };
        let Some(bytes) = bytes else {
            results.push(decoded(FilesRead::Refused(refused("missing".to_owned()))));
            continue;
        };
        let read = match readable(CASE_FILE, &bytes, max_bytes) {
            Ok(read) => read,
            Err(error) => {
                results.push(decoded(FilesRead::Refused(refused(error.code))));
                continue;
            }
        };
        let mut result = decoded(FilesRead::Text(FilesReadText {
            text: read.text.clone(),
            bom: read.bom,
        }));
        result.lines = Some(
            lines_of(&read.text)
                .into_iter()
                .map(str::to_owned)
                .collect(),
        );
        result.ending = Some(ending(line_ending_of(&read.text)));
        result.visible_hash = Some(visible_hash(&read.text));
        results.push(result);
    }
    Ok(FilesDecodeResult { results })
}

/// `like`: current bytes, or absent.
pub fn image(input: FilesImageInput) -> Outcome<FilesImageResult> {
    let mut results = Vec::new();
    for edit in input.edits {
        let like = match edit.like.as_deref() {
            None => Ok(ABSENT),
            Some(like) => decode_text(CASE_FILE, Some(&bytes_of(like)?), MAX_FILE_BYTES),
        };
        let made =
            like.and_then(|like| image_of(CASE_FILE, &edit.text, &like, cap(edit.max_bytes)));
        results.push(match made {
            Err(error) => FilesMade::Refused(refused(error.code)),
            Ok(image) => FilesMade::Bytes(FilesMadeBytes {
                base64: base64_encode(&encode(&image)),
                hash: image.hash,
            }),
        });
    }
    Ok(FilesImageResult { results })
}

/// `name`: find pattern; absent: whole-path glob.
pub fn glob(input: FilesGlobInput) -> Outcome<FilesGlobResult> {
    let results = input
        .checks
        .iter()
        .map(|check| match check.name {
            Some(()) => name_matcher(&check.pattern).matches(&check.path),
            None => glob_matcher(&check.pattern).matches(&check.path),
        })
        .collect();
    Ok(FilesGlobResult { results })
}

pub fn page(input: FilesPageInput) -> Outcome<FilesPageResult> {
    let pages = input
        .pages
        .iter()
        .map(|asked| {
            let offset = asked.offset.map_or(1, |offset| offset as usize);
            let limit = asked.limit.map_or(2000, |limit| limit as usize);
            let page = paged(&input.text, offset, limit);
            let shown = shows(&page);
            FilesPage {
                text: page.text,
                lines: FilesPageLines {
                    from: page.lines.from as i64,
                    to: page.lines.to as i64,
                    of: page.lines.of as i64,
                },
                shows: shown,
            }
        })
        .collect();
    Ok(FilesPageResult { pages })
}

/// Serial unless `together` enables concurrency.
pub fn commit(input: FilesCommitInput, context: &CaseContext) -> Outcome<FilesCommitResult> {
    let root = context.tmp()?;
    plant(root, &input.tree).map_err(failed)?;
    let ports = CommitPorts {
        folder: folder_at(&mounted_at(root, input.root.as_deref()))?,
        locks: PathLocks::new(),
        max_bytes: None,
    };
    let run = |act: &FilesAct| {
        let saw = Arc::new(Mutex::new(None));
        let landed = commit_act(&ports, act_of(act, Arc::clone(&saw)), None);
        async move {
            let committed = landed.await.expect("no cancel token");
            let saw = saw.lock().unwrap_or_else(PoisonError::into_inner).take();
            match committed {
                Ok(_) => FilesCommitted::Ok(FilesCommittedOk { saw }),
                Err(unlanded) => FilesCommitted::Refused(FilesCommittedRefused {
                    code: unlanded.error.code,
                    touched: unlanded.touched.then_some(()),
                }),
            }
        }
    };
    let results = if input.together.is_some() {
        let started: Vec<_> = input.acts.iter().map(run).collect();
        block_on(join_all(started))?
    } else {
        let mut results = Vec::new();
        for act in &input.acts {
            results.push(block_on(run(act))?);
        }
        results
    };
    Ok(FilesCommitResult {
        results,
        tree: dumped(root, "").map_err(failed)?,
    })
}

/// Concurrent answers retain order.
async fn join_all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    let mut held: Vec<Pin<Box<F>>> = futures.into_iter().map(Box::pin).collect();
    let mut done: Vec<Option<F::Output>> = held.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (future, slot) in held.iter_mut().zip(done.iter_mut()) {
            if slot.is_some() {
                continue;
            }
            match future.as_mut().poll(cx) {
                std::task::Poll::Ready(value) => *slot = Some(value),
                std::task::Poll::Pending => pending = true,
            }
        }
        if pending {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    done.into_iter().flatten().collect()
}

fn classify_of(classes: Record<FilesClass>) -> Classify {
    let classes: HashMap<String, FilesClass> = classes
        .iter()
        .map(|(at, held)| (at.to_owned(), *held))
        .collect();
    Arc::new(move |paths: Vec<String>| {
        let mut answers = HashMap::new();
        for at in paths {
            let held = match classes.get(&at).copied().unwrap_or(FilesClass::Plain) {
                FilesClass::Plain => FileClass::Plain,
                FilesClass::Redact => FileClass::Redact,
                FilesClass::Omit => FileClass::Omit,
                FilesClass::Unanswered => continue,
            };
            answers.insert(at, held);
        }
        Box::pin(ready(answers)) as BoxFuture<'static, _>
    })
}

fn ignored_of(ignored: Vec<String>) -> Ignored {
    Arc::new(move |paths: Vec<String>| {
        let out: HashSet<String> = paths
            .into_iter()
            .filter(|at| ignored.contains(at))
            .collect();
        Box::pin(ready(out)) as BoxFuture<'static, _>
    })
}

fn caps_of(caps: Option<&CaseCaps>) -> FilesCaps {
    let wide = |held: Option<u64>| held.map(|held| held as usize);
    caps.map_or_else(FilesCaps::default, |caps| FilesCaps {
        file_bytes: wide(caps.file_bytes),
        walk_entries: wide(caps.walk_entries),
        found_files: wide(caps.found_files),
        listed_entries: wide(caps.listed_entries),
        grep_bytes: wide(caps.grep_bytes),
        grep_ms: caps.grep_ms.map(|held| held as i64),
    })
}

/// Calls serialize; settled results enter ledger.
pub fn pack(input: FilesPackInput, context: &CaseContext) -> Outcome<FilesPackResult> {
    let root = context.tmp()?;
    let seen = Arc::new(Mutex::new(SeenFiles::new()));
    let caps = caps_of(input.caps.as_ref());
    let recorded = Arc::clone(&seen);
    let settle = Box::new(move |outcome: &ToolOutcome| {
        let ok = outcome.status == CallStatus::Ok;
        recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .record(outcome.effect.as_ref(), ok);
    });
    let calls = input
        .calls
        .into_iter()
        .map(|call| PackCall {
            tool: call.tool,
            input: call.input,
            caller: None,
            room: call.room,
            plant: call.plant,
            cancel_after_ms: None,
        })
        .collect();
    let run = PackRun {
        folder: root,
        tree: &input.tree,
        source: "files",
        settle,
        max_input_bytes: Some(files_input_bytes(caps.file_bytes)),
        calls,
    };
    let held: Arc<dyn SeenRead> = seen;
    let answered = mounted_pack(run, || {
        Ok(files_pack(FilesPorts {
            folder: folder_at(&mounted_at(root, input.root.as_deref()))?,
            locks: None,
            seen: Arc::new(move |_: &String| Arc::clone(&held)),
            scope: None,
            ignored: input.ignored.map(ignored_of),
            classify: input.classes.map(classify_of),
            caps,
            scheduler: Arc::new(SystemScheduler::new(runtime())),
        }))
    })?;
    Ok(FilesPackResult {
        answers: answered.answers,
        tree: answered.tree,
    })
}

/// Host-visible tool listings.
pub fn descriptors(_input: FilesDescriptorsInput) -> Outcome<FilesDescriptorsResult> {
    let seen: Arc<dyn SeenRead> = Arc::new(SeenFiles::new());
    let tools = files_pack(FilesPorts {
        folder: folder_at(Path::new("."))?,
        locks: None,
        seen: Arc::new(move |_: &String| Arc::clone(&seen)),
        scope: None,
        ignored: None,
        classify: None,
        caps: FilesCaps::default(),
        scheduler: Arc::new(SystemScheduler::new(runtime())),
    });
    Ok(FilesDescriptorsResult {
        descriptors: pack_descriptors("files", tools)?,
    })
}

/// Every refusal, in TypeScript's order.
pub fn refusals(input: FilesRefusalsInput) -> Outcome<FilesRefusalsResult> {
    let file = input.path.as_str();
    let (count, bytes, limit) = (input.count as usize, input.bytes, input.limit);
    let made = [
        ("missing", refusals::missing(file)),
        ("exists", refusals::exists(file)),
        ("notFile", refusals::not_file(file)),
        ("notFolder", refusals::not_folder(file)),
        ("outsideRoot", refusals::outside_root(file)),
        ("secretFile", refusals::secret_file(file)),
        ("notRead", refusals::not_read(file)),
        ("changedSinceRead", refusals::changed_since_read(file)),
        ("partialRead", refusals::partial_read(file)),
        ("editNotFound", refusals::edit_not_found(file)),
        ("editNotUnique", refusals::edit_not_unique(file, count)),
        ("editNoChange", refusals::edit_no_change(file)),
        ("mixedEndings", refusals::mixed_endings(file)),
        ("tooLarge", refusals::too_large(file, bytes, limit)),
        ("textTooLarge", refusals::text_too_large(file, bytes, limit)),
        ("binary", refusals::binary(file)),
        ("notUtf8", refusals::not_utf8(file)),
        ("nullCharacter", refusals::null_character(file)),
        ("unpairedSurrogates", refusals::unpaired_surrogates(file)),
        ("badPattern", refusals::bad_pattern(&input.reason)),
        ("ioFailed", refusals::io_failed(file, &input.code)),
    ];
    let refusals = made
        .into_iter()
        .map(|(name, failure)| FilesRefusalsResultRefusalsItem {
            name: name.to_owned(),
            failure,
        })
        .collect();
    Ok(FilesRefusalsResult { refusals })
}
