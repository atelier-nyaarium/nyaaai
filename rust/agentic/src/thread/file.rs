//! A conversation in one file: a snapshot, then a line for each event. For a file with one writer.

use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use nyaaai_contract::json::{Value, parse_json, stringify_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::thread::Thread;
use nyaaai_contract::shapes::thread_event::{Replayed, ThreadEvent};

use super::apply::replay;

/// `None` when there is no file.
pub fn read_thread_file(path: &Path) -> io::Result<Option<Replayed>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.split('\n');
    let thread = lines
        .next()
        .and_then(parse_json)
        .and_then(|value| Thread::decode(&value).ok())
        .ok_or_else(|| {
            let message = format!("{} holds no conversation", path.display());
            io::Error::new(ErrorKind::InvalidData, message)
        })?;
    let events: Vec<Value> = lines
        .map(|line| parse_json(line).unwrap_or(Value::Null))
        .collect();
    Ok(Some(replay(thread, &events)))
}

/// A write cut short stays on its own line, which a read skips.
pub fn append_thread_file(path: &Path, event: &ThreadEvent) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).open(path)?;
    file.write_all(format!("\n{}", stringify_json(&event.encode())).as_bytes())?;
    file.sync_all()
}

/// Replaces the file, its events included.
pub fn write_thread_file(path: &Path, thread: &Thread) -> io::Result<()> {
    let mut next = OsString::from(path);
    next.push(".next");
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&next)?;
    file.write_all(stringify_json(&thread.encode()).as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(next, path)
}
