//! Disk folder operations.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::paths::{ResolvedIn, resolve_in};

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Folder,
    Link,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderEntry {
    pub name: String,
    pub kind: EntryKind,
}

/// Expected filesystem refusals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderFault {
    /// Requires the resolved path.
    NotReal,
    Missing,
    NotFile,
    NotFolder,
    Exists,
    TooLarge {
        bytes: u64,
    },
    /// OS error code.
    Failed {
        code: String,
    },
}

pub type FolderDone = Result<(), FolderFault>;

pub type FolderRead = Result<Vec<u8>, FolderFault>;

/// More entries remain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderListed {
    pub entries: Vec<FolderEntry>,
    pub more: bool,
}

pub type FolderList = Result<FolderListed, FolderFault>;

/// Methods require resolved paths; link swaps can race file opens.
pub trait Folder: Send + Sync {
    /// Canonical root path.
    fn root(&self) -> &Path;

    /// Resolves caller spelling.
    fn resolve(&self, raw: &str) -> ResolvedIn;

    fn read(&self, file: &str, max_bytes: usize) -> FolderRead;

    /// Replaces an existing file.
    fn write(&self, file: &str, bytes: &[u8]) -> FolderDone;

    /// Exclusive create makes parents; parent files yield `NotFolder`, folders `NotFile`.
    fn create(&self, file: &str, bytes: &[u8]) -> FolderDone;

    fn remove(&self, file: &str) -> FolderDone;

    /// First `max` entries, in filesystem order.
    fn list(&self, folder: &str, max: usize) -> FolderList;

    /// Exclusive; makes parents; `exists` for anything at the path.
    fn make_folder(&self, folder: &str) -> FolderDone;

    /// A folder and all under it. Links are removed, not followed. Not the root.
    fn remove_tree(&self, folder: &str) -> FolderDone;

    /// A file or a folder, within the root. `exists` for anything at `to`; its parent must be there.
    fn rename(&self, from: &str, to: &str) -> FolderDone;
}

#[derive(Debug, Clone)]
pub struct DiskFolder {
    base: PathBuf,
    /// Absolute paths may name it.
    written: PathBuf,
}

////////////////////////////////
//  Functions & Helpers

#[cfg(unix)]
fn errno_name(code: i32) -> Option<&'static str> {
    let name = match code {
        1 => "EPERM",
        2 => "ENOENT",
        4 => "EINTR",
        5 => "EIO",
        6 => "ENXIO",
        9 => "EBADF",
        12 => "ENOMEM",
        13 => "EACCES",
        16 => "EBUSY",
        17 => "EEXIST",
        18 => "EXDEV",
        19 => "ENODEV",
        20 => "ENOTDIR",
        21 => "EISDIR",
        22 => "EINVAL",
        23 => "ENFILE",
        24 => "EMFILE",
        26 => "ETXTBSY",
        27 => "EFBIG",
        28 => "ENOSPC",
        30 => "EROFS",
        31 => "EMLINK",
        _ => return platform_errno_name(code),
    };
    Some(name)
}

/// OS-specific errno values.
#[cfg(target_os = "linux")]
fn platform_errno_name(code: i32) -> Option<&'static str> {
    match code {
        11 => Some("EAGAIN"),
        36 => Some("ENAMETOOLONG"),
        39 => Some("ENOTEMPTY"),
        40 => Some("ELOOP"),
        122 => Some("EDQUOT"),
        _ => None,
    }
}

#[cfg(all(unix, not(target_os = "linux")))]
fn platform_errno_name(code: i32) -> Option<&'static str> {
    match code {
        35 => Some("EAGAIN"),
        62 => Some("ELOOP"),
        63 => Some("ENAMETOOLONG"),
        66 => Some("ENOTEMPTY"),
        69 => Some("EDQUOT"),
        _ => None,
    }
}

#[cfg(not(unix))]
fn errno_name(_code: i32) -> Option<&'static str> {
    None
}

fn kind_name(kind: io::ErrorKind) -> &'static str {
    match kind {
        io::ErrorKind::NotFound => "ENOENT",
        io::ErrorKind::PermissionDenied => "EPERM",
        io::ErrorKind::AlreadyExists => "EEXIST",
        io::ErrorKind::NotADirectory => "ENOTDIR",
        io::ErrorKind::IsADirectory => "EISDIR",
        io::ErrorKind::DirectoryNotEmpty => "ENOTEMPTY",
        io::ErrorKind::ReadOnlyFilesystem => "EROFS",
        io::ErrorKind::StorageFull => "ENOSPC",
        io::ErrorKind::ResourceBusy => "EBUSY",
        io::ErrorKind::InvalidFilename => "ENAMETOOLONG",
        io::ErrorKind::InvalidInput => "EINVAL",
        io::ErrorKind::Interrupted => "EINTR",
        _ => "unknown",
    }
}

/// Returns Node-style error codes.
fn code_of(error: &io::Error) -> String {
    error
        .raw_os_error()
        .and_then(errno_name)
        .unwrap_or_else(|| kind_name(error.kind()))
        .to_owned()
}

fn failed(error: io::Error) -> FolderFault {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory => FolderFault::Missing,
        _ => FolderFault::Failed {
            code: code_of(&error),
        },
    }
}

fn kind_of(entry: &fs::DirEntry) -> EntryKind {
    match entry.file_type() {
        Ok(held) if held.is_symlink() => EntryKind::Link,
        Ok(held) if held.is_dir() => EntryKind::Folder,
        Ok(held) if held.is_file() => EntryKind::File,
        _ => EntryKind::Other,
    }
}

/// Canonicalizes the root.
pub fn disk_folder(root: &Path) -> io::Result<DiskFolder> {
    Ok(DiskFolder {
        base: fs::canonicalize(root)?,
        written: std::path::absolute(root)?,
    })
}

impl DiskFolder {
    /// Rejects paths changed by resolution.
    fn placed(&self, file: &str) -> Option<PathBuf> {
        match resolve_in(&self.base, file) {
            Ok(path) if path == file => Some(if file == "." {
                self.base.clone()
            } else {
                file.split('/')
                    .fold(self.base.clone(), |at, part| at.join(part))
            }),
            _ => None,
        }
    }
}

impl Folder for DiskFolder {
    fn root(&self) -> &Path {
        &self.base
    }

    fn resolve(&self, raw: &str) -> ResolvedIn {
        resolve_in(&self.written, raw)
    }

    fn read(&self, file: &str, max_bytes: usize) -> FolderRead {
        let at = self.placed(file).ok_or(FolderFault::NotReal)?;
        let found = fs::symlink_metadata(&at).map_err(failed)?;
        if !found.is_file() {
            return Err(FolderFault::NotFile);
        }
        if found.len() > max_bytes as u64 {
            return Err(FolderFault::TooLarge { bytes: found.len() });
        }
        let mut bytes = Vec::with_capacity(found.len() as usize);
        File::open(&at)
            .and_then(|file| file.take(max_bytes as u64 + 1).read_to_end(&mut bytes))
            .map_err(failed)?;
        // File grew after stat.
        if bytes.len() > max_bytes {
            return Err(FolderFault::TooLarge {
                bytes: bytes.len() as u64,
            });
        }
        Ok(bytes)
    }

    fn write(&self, file: &str, bytes: &[u8]) -> FolderDone {
        let at = self.placed(file).ok_or(FolderFault::NotReal)?;
        if !fs::symlink_metadata(&at).map_err(failed)?.is_file() {
            return Err(FolderFault::NotFile);
        }
        fs::write(&at, bytes).map_err(failed)
    }

    fn create(&self, file: &str, bytes: &[u8]) -> FolderDone {
        let at = self.placed(file).ok_or(FolderFault::NotReal)?;
        if let Some(parent) = at.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            return Err(match error.kind() {
                io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory => {
                    FolderFault::NotFolder
                }
                _ => FolderFault::Failed {
                    code: code_of(&error),
                },
            });
        }
        match OpenOptions::new().write(true).create_new(true).open(&at) {
            Ok(mut made) => made.write_all(bytes).map_err(failed),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let folder = fs::symlink_metadata(&at).is_ok_and(|there| there.is_dir());
                Err(if folder {
                    FolderFault::NotFile
                } else {
                    FolderFault::Exists
                })
            }
            Err(error) => Err(failed(error)),
        }
    }

    fn remove(&self, file: &str) -> FolderDone {
        let at = self.placed(file).ok_or(FolderFault::NotReal)?;
        if !fs::symlink_metadata(&at).map_err(failed)?.is_file() {
            return Err(FolderFault::NotFile);
        }
        fs::remove_file(&at).map_err(failed)
    }

    fn list(&self, folder: &str, max: usize) -> FolderList {
        let at = self.placed(folder).ok_or(FolderFault::NotReal)?;
        if !fs::symlink_metadata(&at).map_err(failed)?.is_dir() {
            return Err(FolderFault::NotFolder);
        }
        let mut entries = Vec::new();
        let mut more = false;
        // Stops reading at the cap.
        for entry in fs::read_dir(&at).map_err(failed)? {
            if entries.len() == max {
                more = true;
                break;
            }
            let entry = entry.map_err(failed)?;
            entries.push(FolderEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind: kind_of(&entry),
            });
        }
        Ok(FolderListed { entries, more })
    }

    fn make_folder(&self, folder: &str) -> FolderDone {
        let at = self.placed(folder).ok_or(FolderFault::NotReal)?;
        if let Some(parent) = at.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            return Err(match error.kind() {
                io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory => {
                    FolderFault::NotFolder
                }
                _ => FolderFault::Failed {
                    code: code_of(&error),
                },
            });
        }
        match fs::create_dir(&at) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(FolderFault::Exists),
            Err(error) => Err(FolderFault::Failed {
                code: code_of(&error),
            }),
        }
    }

    fn remove_tree(&self, folder: &str) -> FolderDone {
        let at = self.placed(folder).ok_or(FolderFault::NotReal)?;
        if folder == "." {
            return Err(FolderFault::Failed {
                code: "EBUSY".to_owned(),
            });
        }
        if !fs::symlink_metadata(&at).map_err(failed)?.is_dir() {
            return Err(FolderFault::NotFolder);
        }
        fs::remove_dir_all(&at).map_err(failed)
    }

    fn rename(&self, from: &str, to: &str) -> FolderDone {
        let source = self.placed(from).ok_or(FolderFault::NotReal)?;
        let target = self.placed(to).ok_or(FolderFault::NotReal)?;
        if from == "." || to == "." {
            return Err(FolderFault::Failed {
                code: "EBUSY".to_owned(),
            });
        }
        fs::symlink_metadata(&source).map_err(failed)?;
        if fs::symlink_metadata(&target).is_ok() {
            return Err(FolderFault::Exists);
        }
        match fs::rename(&source, &target) {
            Ok(()) => Ok(()),
            Err(error) => {
                let code = code_of(&error);
                // A folder that came to be there between the look and the move.
                if code == "ENOTEMPTY" || code == "EEXIST" {
                    Err(FolderFault::Exists)
                } else {
                    Err(failed(error))
                }
            }
        }
    }
}
