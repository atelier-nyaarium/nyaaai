//! Claude Code session rows.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::time::{Clock, SystemClock};
use nyaaai_process::paths::is_inside;

use super::session_cut::{CutPorts, Lines};
use super::session_row::is_file_name;
use super::session_summary::BuiltPorts;
use crate::cli_run::private_file;

const READ_CHUNK_BYTES: usize = 1 << 20;

/// Ends the name of a session file not yet whole.
const WRITING: &str = ".writing";

/// Replaces invalid bytes; keeps BOM.
fn decoded(row: &[u8]) -> String {
    String::from_utf8_lossy(row).into_owned()
}

/// LF rows; drops incomplete tails.
pub fn lines_of(bytes: &[u8]) -> Vec<String> {
    let mut rows = Vec::new();
    let mut from = 0;
    while let Some(at) = bytes[from..].iter().position(|byte| *byte == b'\n') {
        rows.push(decoded(&bytes[from..from + at]));
        from += at + 1;
    }
    rows
}

/// Read-only LF row stream.
pub fn session_lines(file: &Path) -> io::Result<impl Iterator<Item = io::Result<String>> + use<>> {
    session_lines_by(file, READ_CHUNK_BYTES)
}

pub(crate) fn session_lines_by(
    file: &Path,
    chunk_bytes: usize,
) -> io::Result<impl Iterator<Item = io::Result<String>> + use<>> {
    let mut reader = BufReader::with_capacity(chunk_bytes, File::open(file)?);
    Ok(std::iter::from_fn(move || {
        let mut row = Vec::new();
        match reader.read_until(b'\n', &mut row) {
            Ok(_) if row.last() == Some(&b'\n') => {
                row.pop();
                Some(Ok(decoded(&row)))
            }
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        }
    }))
}

/// Each line and its LF.
pub fn write_lines<W: Write>(
    out: &mut W,
    lines: impl Iterator<Item = io::Result<String>>,
) -> io::Result<()> {
    for line in lines {
        out.write_all(line?.as_bytes())?;
        out.write_all(b"\n")?;
    }
    out.flush()
}

/// File-backed session cut ports.
#[derive(Debug, Clone)]
pub struct FileCutPorts {
    pub source: PathBuf,
    pub out: PathBuf,
    pub cli_version: String,
    /// Output cannot be inside this folder.
    pub keep_out_of: Option<PathBuf>,
}

impl FileCutPorts {
    pub fn built(&self, session_id: &str) -> PathBuf {
        self.out.join(format!("{session_id}.jsonl"))
    }

    /// Filename-only session id.
    fn target(&self, session_id: &str) -> io::Result<PathBuf> {
        if !is_file_name(session_id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the session id is not a file name",
            ));
        }
        Ok(self.built(session_id))
    }
}

impl CutPorts for FileCutPorts {
    fn read(&self) -> io::Result<Lines<'_>> {
        Ok(Box::new(session_lines(&self.source)?))
    }

    fn source_path(&self) -> String {
        self.source.to_string_lossy().into_owned()
    }

    fn create(&self, session_id: &str, lines: &[String]) -> io::Result<()> {
        if let Some(kept) = &self.keep_out_of
            && is_inside(&self.out, kept)?
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is inside {}", self.out.display(), kept.display()),
            ));
        }
        fs::create_dir_all(&self.out)?;
        let target = self.target(session_id)?;
        if fs::symlink_metadata(&target).is_ok() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{} is there", target.display()),
            ));
        }
        // Written beside its name first: a crash partway leaves no session to list.
        let mut temp = target.clone().into_os_string();
        temp.push(WRITING);
        let temp = PathBuf::from(temp);
        let written = {
            let mut out = BufWriter::new(private_file(&temp)?);
            write_lines(&mut out, lines.iter().cloned().map(Ok))
        }
        .and_then(|()| fs::rename(&temp, &target));
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
    }

    fn read_built(&self, session_id: &str) -> io::Result<Lines<'_>> {
        Ok(Box::new(session_lines(&self.target(session_id)?)?))
    }

    fn discard(&self, session_id: &str) -> io::Result<()> {
        let file = self.target(session_id)?;
        // A session the CLI ran may have a folder beside its file.
        match fs::remove_dir_all(file.with_extension("")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        fs::remove_file(file)
    }

    fn ids(&self) -> &dyn Ids {
        &RandomIds
    }

    fn clock(&self) -> &dyn Clock {
        &SystemClock
    }

    fn cli_version(&self) -> io::Result<String> {
        Ok(self.cli_version.clone())
    }
}

impl BuiltPorts for FileCutPorts {
    fn built_path(&self, session_id: &str) -> String {
        self.built(session_id).to_string_lossy().into_owned()
    }
}
