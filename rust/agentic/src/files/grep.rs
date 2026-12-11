//! Line-by-line file-text search.

use std::sync::Arc;

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::pattern::Pattern;
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_contract::text::{head_of, index_of_text, slice_text, strict_utf8, text_length};
use nyaaai_contract::time::Scheduler;
use nyaaai_process::folder::{Folder, FolderFault};

use super::refusals;
use super::text::{MAX_FILE_BYTES, lines_of};

////////////////////////////////
//  Interfaces & Types

/// 1-based lines; UTF-16 columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepHit {
    pub file: String,
    pub line: usize,
    pub column: usize,
    /// Full or cut line.
    pub text: String,
}

/// More hits than limit; some text unsearched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepAnswer {
    pub matches: Vec<GrepHit>,
    pub truncated: bool,
    pub scan_incomplete: bool,
}

/// First match's UTF-16 offset.
#[derive(Debug)]
pub enum LineFinder {
    Plain(String),
    Regex(Pattern),
}

pub type Finder = Result<LineFinder, ToolFailure>;

#[derive(Clone)]
pub struct GrepPorts {
    pub folder: Arc<dyn Folder>,
    /// Default: `MAX_FILE_BYTES`.
    pub max_bytes: Option<usize>,
    /// Default: `GREP_READ_BYTES`.
    pub max_read_bytes: Option<usize>,
    /// Default: `GREP_MS`.
    pub max_ms: Option<i64>,
    pub scheduler: Arc<dyn Scheduler>,
}

pub struct GrepScan<'a> {
    /// Ordered root-relative paths.
    pub files: &'a [String],
    /// False on incomplete listing.
    pub complete: bool,
    pub finder: &'a LineFinder,
    /// Clamp: `1..=GREP_MAX_LIMIT`; default `GREP_LIMIT`.
    pub limit: Option<usize>,
}

/// Deadline and yield clock.
struct Turns<'a> {
    clock: &'a dyn Scheduler,
    cancel: &'a CancelToken,
    ends_ms: i64,
    turn_ms: i64,
    late: bool,
}

////////////////////////////////
//  Constants

pub const GREP_LIMIT: usize = 50;

pub const GREP_MAX_LIMIT: usize = 200;

/// Displayed UTF-16 line cap.
pub const GREP_LINE: usize = 300;

/// UTF-16 cut context.
const GREP_LEAD: usize = 100;

/// Regex UTF-16 cap.
pub const GREP_PATTERN_LINE: usize = 10_000;

pub const GREP_READ_BYTES: usize = 64 * 1024 * 1024;

pub const GREP_MS: i64 = 10_000;

/// Yield interval in milliseconds.
const SLICE_MS: i64 = 20;

/// Lines between clock checks.
const SLICE_LINES: usize = 64;

const SLASH: char = '/';

////////////////////////////////
//  Functions & Helpers

/// Slash form needs `ims` flags, each once, and a non-empty source; otherwise the whole input is the source.
fn regex_parts(pattern: &str) -> (&str, &str) {
    let Some(close) = pattern.rfind(SLASH) else {
        return (pattern, "");
    };
    if !pattern.starts_with(SLASH) || close == 0 {
        return (pattern, "");
    }
    let source = &pattern[1..close];
    if source.is_empty() {
        return (pattern, "");
    }
    let flags = &pattern[close + 1..];
    let mut seen = [false; 3];
    for unit in flags.bytes() {
        let place = match unit {
            b'i' => 0,
            b'm' => 1,
            b's' => 2,
            _ => return (pattern, ""),
        };
        if seen[place] {
            return (pattern, "");
        }
        seen[place] = true;
    }
    (source, flags)
}

impl LineFinder {
    pub fn find(&self, line: &str) -> Option<usize> {
        match self {
            Self::Plain(text) => index_of_text(line, text, 0),
            Self::Regex(compiled) => compiled.find(line, 0).map(|found| found.start),
        }
    }

    /// Regex input cap; a plain literal reads the whole line.
    pub fn line_cap(&self) -> Option<usize> {
        match self {
            Self::Plain(_) => None,
            Self::Regex(_) => Some(GREP_PATTERN_LINE),
        }
    }
}

/// Regex, bare or `/source/flags`; a bare literal searches the whole line.
pub fn line_finder(pattern: &str) -> Finder {
    let (source, flags) = regex_parts(pattern);
    let compiled = Pattern::compile(source, flags)
        .map_err(|error| refusals::bad_pattern(&error.to_string()))?;
    if source == pattern
        && let Some(literal) = compiled.literal()
    {
        return Ok(LineFinder::Plain(literal));
    }
    Ok(LineFinder::Regex(compiled))
}

fn shown(line: &str, at: usize) -> String {
    let length = text_length(line);
    if length <= GREP_LINE {
        return line.to_owned();
    }
    let from = at.saturating_sub(GREP_LEAD).min(length - GREP_LINE);
    slice_text(line, from, from + GREP_LINE).to_owned()
}

impl Turns<'_> {
    /// False on timeout, cancel.
    async fn goes_on(&mut self) -> bool {
        let now = self.clock.now_ms();
        if now >= self.ends_ms {
            self.late = true;
        } else if now - self.turn_ms >= SLICE_MS {
            self.clock.sleep(0, self.cancel).await;
            self.turn_ms = self.clock.now_ms();
        }
        !self.late && !self.cancel.is_cancelled()
    }
}

/// Ordered one-hit-per-line search; skips oversized, binary, invalid UTF-8, or missing files; yields per slice; callers drop cancelled results.
pub async fn grep(ports: &GrepPorts, scan: GrepScan<'_>, cancel: &CancelToken) -> GrepAnswer {
    let max_bytes = ports.max_bytes.unwrap_or(MAX_FILE_BYTES);
    let max_read = ports.max_read_bytes.unwrap_or(GREP_READ_BYTES);
    let clock = ports.scheduler.as_ref();
    let limit = scan.limit.unwrap_or(GREP_LIMIT).clamp(1, GREP_MAX_LIMIT);
    let line_cap = scan.finder.line_cap();
    let now = clock.now_ms();
    let mut turns = Turns {
        clock,
        cancel,
        ends_ms: now + ports.max_ms.unwrap_or(GREP_MS),
        turn_ms: now,
        late: false,
    };
    let mut matches: Vec<GrepHit> = Vec::new();
    let mut complete = scan.complete;
    let mut read = 0;
    'files: for file in scan.files {
        if matches.len() > limit || !turns.goes_on().await {
            break;
        }
        let allowed = max_bytes.min(max_read.saturating_sub(read));
        let bytes = match ports.folder.read(file, allowed) {
            Ok(bytes) => bytes,
            Err(FolderFault::TooLarge { bytes }) if bytes <= max_bytes as u64 => {
                // Aggregate read cap hit.
                complete = false;
                break;
            }
            Err(_) => continue,
        };
        read += bytes.len();
        if bytes.contains(&0) {
            continue;
        }
        let Some(text) = strict_utf8(&bytes) else {
            continue;
        };
        // Extra hit marks truncation.
        for (index, line) in lines_of(text).into_iter().enumerate() {
            if matches.len() > limit {
                break 'files;
            }
            if index % SLICE_LINES == SLICE_LINES - 1 && !turns.goes_on().await {
                break 'files;
            }
            let head = match line_cap {
                Some(cap) if text_length(line) > cap => head_of(line, cap),
                _ => line,
            };
            if head.len() < line.len() {
                complete = false;
            }
            if let Some(at) = scan.finder.find(head) {
                matches.push(GrepHit {
                    file: file.clone(),
                    line: index + 1,
                    column: at + 1,
                    text: shown(line, at),
                });
            }
        }
    }
    if turns.late {
        complete = false;
    }
    let truncated = matches.len() > limit;
    matches.truncate(limit);
    GrepAnswer {
        matches,
        truncated,
        scan_incomplete: !complete,
    }
}
