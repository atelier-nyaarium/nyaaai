//! A job's output by line.

use nyaaai_contract::number::number_text;
use nyaaai_contract::text::{slice_text, text_length};

use crate::files::grep::LineFinder;
use crate::files::text::lines_of;
use crate::prompts::shell_line_cut;

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// One-based, counted from the first line of output.
    pub number: u64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownSpan {
    pub from: i64,
    pub to: i64,
}

/// One window read from a cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorRead {
    pub rows: Vec<Row>,
    /// The first line read.
    pub start: u64,
    /// The line after the last line read.
    pub next: u64,
    pub matches: Option<u64>,
    pub scan_incomplete: bool,
    /// Lines a `hide` finder took out.
    pub hidden_lines: Vec<u64>,
}

////////////////////////////////
//  Constants

/// UTF-16 units of a line shown.
pub const LINE_UNITS: usize = 2000;

////////////////////////////////
//  Functions & Helpers

/// A long line keeps its start, or the part around `at`. Each cut end says what it left out.
fn cut_line(line: &str, at: usize) -> String {
    if text_length(line) <= LINE_UNITS {
        return line.to_owned();
    }
    let from = at
        .saturating_sub(LINE_UNITS / 4)
        .min(text_length(line) - LINE_UNITS);
    let before = text_length(slice_text(line, 0, from));
    let shown = slice_text(line, from, from + LINE_UNITS);
    let mark = |count: usize| {
        if count > 0 {
            shell_line_cut(&number_text(count as f64))
        } else {
            String::new()
        }
    };
    format!(
        "{}{}{}",
        mark(before),
        shown,
        mark(text_length(line) - before - text_length(shown))
    )
}

////////////////////////////////
//  Functions

/// One window from `start`; a finder hides the lines it misses, and `hide` lines a mute takes out.
pub fn cursor_rows(
    text: &str,
    first: u64,
    start: u64,
    limit: usize,
    find: Option<&LineFinder>,
    hide: Option<&LineFinder>,
) -> CursorRead {
    let lines = lines_of(text);
    let from = start.saturating_sub(first) as usize;
    if from >= lines.len() {
        return CursorRead {
            rows: Vec::new(),
            start,
            next: start,
            matches: find.map(|_| 0),
            scan_incomplete: false,
            hidden_lines: Vec::new(),
        };
    }
    let end = (from + limit.max(1)).min(lines.len());
    let find_cap = find.and_then(LineFinder::line_cap);
    let hide_cap = hide.and_then(LineFinder::line_cap);
    let mut rows = Vec::new();
    let mut matches = find.map(|_| 0);
    let mut scan_incomplete = false;
    let mut hidden_lines = Vec::new();
    for (at, line) in lines.iter().enumerate().take(end).skip(from) {
        if let Some(hider) = hide {
            let searched = match hide_cap {
                Some(cap) if text_length(line) > cap => slice_text(line, 0, cap),
                _ => line,
            };
            if hider.find(searched).is_some() {
                hidden_lines.push(first + at as u64);
                continue;
            }
        }
        let searched = match find_cap {
            Some(cap) if text_length(line) > cap => slice_text(line, 0, cap),
            _ => line,
        };
        if text_length(searched) < text_length(line) {
            scan_incomplete = true;
        }
        let found = find.and_then(|finder| finder.find(searched));
        if find.is_some() && found.is_none() {
            continue;
        }
        rows.push(Row {
            number: first + at as u64,
            text: cut_line(line, found.unwrap_or(0)),
        });
        if let Some(count) = &mut matches {
            *count += 1;
        }
    }
    CursorRead {
        rows,
        start,
        next: first + end as u64,
        matches,
        scan_incomplete,
        hidden_lines,
    }
}

/// The most rows that fit, never under one: the last ones, or the first with `from_start`.
pub fn fitted_rows(
    rows: &[Row],
    from_start: bool,
    fits: &mut dyn FnMut(&[Row]) -> bool,
) -> Vec<Row> {
    if rows.len() <= 1 || fits(rows) {
        return rows.to_vec();
    }
    // Low fits; high fails.
    let mut low = 1;
    let mut high = rows.len();
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        let kept = if from_start {
            &rows[..middle]
        } else {
            &rows[rows.len() - middle..]
        };
        if fits(kept) {
            low = middle;
        } else {
            high = middle;
        }
    }
    if from_start {
        rows[..low].to_vec()
    } else {
        rows[rows.len() - low..].to_vec()
    }
}

/// First and last number shown. No rows: an empty span at `at`.
pub fn shown_span(rows: &[Row], at: u64) -> ShownSpan {
    match (rows.first(), rows.last()) {
        (Some(first), Some(last)) => ShownSpan {
            from: first.number as i64,
            to: last.number as i64,
        },
        _ => ShownSpan {
            from: at as i64,
            to: at as i64 - 1,
        },
    }
}

/// As a terminal shows them.
pub fn plain_text(rows: &[Row]) -> String {
    rows.iter()
        .map(|row| row.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Number, tab, line.
pub fn numbered_text(rows: &[Row]) -> String {
    rows.iter()
        .map(|row| format!("{}\t{}", number_text(row.number as f64), row.text))
        .collect::<Vec<_>>()
        .join("\n")
}
