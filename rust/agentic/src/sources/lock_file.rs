//! The lock as a file. For a file one process changes at a time.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use nyaaai_contract::json::canonical_json;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::sources::Lock;

use super::lock::{empty_lock, sound_lock};

/// A lock's file, read: the lock, or a file that is not one.
pub enum LockRead {
    Lock(Lock),
    Invalid,
}

/// One text for one lock, however it was changed.
pub fn lock_text(lock: &Lock) -> String {
    canonical_json(&lock.encode())
}

/// Undefined: not a lock, or one the changes here would not have made.
pub fn lock_of(text: &str) -> Option<Lock> {
    let read = Lock::decode_text(text).ok()?;
    sound_lock(&read).then_some(read)
}

/// The empty lock when there is no file. `invalid`: a file that is not a lock.
pub fn read_lock_file(path: &Path) -> io::Result<LockRead> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Ok(LockRead::Lock(empty_lock()));
        }
        Err(error) => return Err(error),
    };
    let text = String::from_utf8_lossy(&bytes);
    Ok(match lock_of(&text) {
        Some(lock) => LockRead::Lock(lock),
        None => LockRead::Invalid,
    })
}

/// Replaces the file. Its folder is there.
pub fn write_lock_file(path: &Path, lock: &Lock) -> io::Result<()> {
    let mut next = OsString::from(path);
    next.push(".next");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&next)?;
    file.write_all(lock_text(lock).as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(next, path)
}
