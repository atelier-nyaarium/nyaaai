//! Rules read under lock.

use std::future::{Future, ready};
use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_process::folder::{Folder, FolderFault};
use nyaaai_process::locks::PathLocks;

use super::refusals;
use super::rules::{Ruled, creation};
use super::seen::SeenView;
use super::text::{ABSENT, Image, Imaged, MAX_FILE_BYTES, decode, encode};

////////////////////////////////
//  Interfaces & Types

pub type Compose = Box<dyn FnOnce(&Image) -> Ruled + Send>;

pub type Check = Box<dyn FnOnce(&Image) -> Option<ToolFailure> + Send>;

/// Resolved root-relative path.
pub enum FileAct {
    Write { file: String, compose: Compose },
    Create { file: String, text: String },
    Delete { file: String, check: Check },
}

/// Resulting image and view.
#[derive(Debug, Clone, PartialEq)]
pub struct Landed {
    pub image: Image,
    pub view: Option<SeenView>,
}

/// Only I/O failures may leave partial writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Unlanded {
    pub error: ToolFailure,
    pub touched: bool,
}

pub type Committed = Result<Landed, Unlanded>;

#[derive(Clone)]
pub struct CommitPorts {
    pub folder: Arc<dyn Folder>,
    pub locks: PathLocks,
    /// Default `MAX_FILE_BYTES`.
    pub max_bytes: Option<usize>,
}

////////////////////////////////
//  Functions & Helpers

impl FileAct {
    pub fn file(&self) -> &str {
        match self {
            Self::Write { file, .. } | Self::Create { file, .. } | Self::Delete { file, .. } => {
                file
            }
        }
    }
}

fn refused(error: ToolFailure) -> Unlanded {
    Unlanded {
        error,
        touched: false,
    }
}

pub fn fault_refusal(file: &str, fault: &FolderFault, max_bytes: usize) -> ToolFailure {
    match fault {
        FolderFault::Missing => refusals::missing(file),
        FolderFault::NotFile => refusals::not_file(file),
        FolderFault::NotFolder => refusals::not_folder(file),
        FolderFault::Exists => refusals::exists(file),
        FolderFault::TooLarge { bytes } => refusals::too_large(file, *bytes, max_bytes as u64),
        FolderFault::NotReal => refusals::outside_root(file),
        FolderFault::Failed { code } => refusals::io_failed(file, code),
    }
}

fn unlanded(file: &str, fault: &FolderFault, max_bytes: usize) -> Unlanded {
    Unlanded {
        error: fault_refusal(file, fault, max_bytes),
        touched: matches!(fault, FolderFault::Failed { .. }),
    }
}

fn parent_of(file: &str) -> &str {
    file.rfind('/').map_or(".", |cut| &file[..cut])
}

fn before(folder: &dyn Folder, file: &str, max_bytes: usize) -> Imaged {
    match folder.read(file, max_bytes) {
        Ok(bytes) => decode(file, Some(&bytes), max_bytes),
        Err(FolderFault::Missing) => Ok(ABSENT),
        Err(fault) => Err(fault_refusal(file, &fault, max_bytes)),
    }
}

fn land(folder: &dyn Folder, act: FileAct, max_bytes: usize) -> Committed {
    let (file, compose) = match act {
        FileAct::Create { file, text } => {
            let made = creation(&file, &text, max_bytes).map_err(refused)?;
            return match folder.create(&file, &encode(&made.image)) {
                Ok(()) => Ok(Landed {
                    image: Image::Present(made.image),
                    view: Some(made.view),
                }),
                // Report the parent.
                Err(FolderFault::NotFolder) => Err(refused(refusals::not_folder(parent_of(&file)))),
                Err(fault) => Err(unlanded(&file, &fault, max_bytes)),
            };
        }
        FileAct::Delete { file, check } => {
            let held = before(folder, &file, max_bytes).map_err(refused)?;
            if let Some(error) = check(&held) {
                return Err(refused(error));
            }
            return match folder.remove(&file) {
                Ok(()) => Ok(Landed {
                    image: ABSENT,
                    view: None,
                }),
                Err(fault) => Err(refused(fault_refusal(&file, &fault, max_bytes))),
            };
        }
        FileAct::Write { file, compose } => (file, compose),
    };
    let held = before(folder, &file, max_bytes).map_err(refused)?;
    let ruled = compose(&held).map_err(refused)?;
    match folder.write(&file, &encode(&ruled.image)) {
        Ok(()) => Ok(Landed {
            image: Image::Present(ruled.image),
            view: Some(ruled.view),
        }),
        Err(fault) => Err(unlanded(&file, &fault, max_bytes)),
    }
}

/// Per-file serialized; `None` when cancelled before landing.
pub fn commit(
    ports: &CommitPorts,
    act: FileAct,
    cancel: Option<CancelToken>,
) -> impl Future<Output = Option<Committed>> + Send + use<> {
    let max_bytes = ports.max_bytes.unwrap_or(MAX_FILE_BYTES);
    let root = ports.folder.root();
    let at = match act.file() {
        "." => root.to_owned(),
        file => root.join(file),
    };
    let folder = Arc::clone(&ports.folder);
    ports.locks.hold(&[at], move || {
        let cancelled = cancel.is_some_and(|cancel| cancel.is_cancelled());
        ready((!cancelled).then(|| land(folder.as_ref(), act, max_bytes)))
    })
}
