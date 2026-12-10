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

#[derive(Debug, Default, Clone, Copy)]
pub struct LineQuery<'a> {
    /// One-based. Absent: the last rows.
    pub offset: Option<u64>,
    pub limit: usize,
    pub find: Option<&'a LineFinder>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinePage {
    pub rows: Vec<Row>,
    /// Lines `find` matched from `offset` on.
    pub matches: Option<u64>,
    pub scan_incomplete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownSpan {
    pub from: i64,
    pub to: i64,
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

/// The rows a query picks. `text` starts at line `first`.
pub fn picked_rows(text: &str, first: u64, query: &LineQuery<'_>) -> LinePage {
    let lines = lines_of(text);
    let start = query
        .offset
        .map_or(0, |offset| offset.saturating_sub(first)) as usize;
    let Some(finder) = query.find else {
        let from = match query.offset {
            None => lines.len().saturating_sub(query.limit),
            Some(_) => start,
        };
        let mut rows = Vec::new();
        for (at, line) in lines.iter().enumerate().skip(from) {
            if rows.len() >= query.limit {
                break;
            }
            rows.push(Row {
                number: first + at as u64,
                text: cut_line(line, 0),
            });
        }
        return LinePage {
            rows,
            matches: None,
            scan_incomplete: false,
        };
    };
    let find_cap = finder.line_cap();
    let mut hits = Vec::new();
    let mut scan_incomplete = false;
    for (at, line) in lines.iter().enumerate().skip(start) {
        let searched = match find_cap {
            Some(cap) if text_length(line) > cap => slice_text(line, 0, cap),
            _ => line,
        };
        if text_length(searched) < text_length(line) {
            scan_incomplete = true;
        }
        if let Some(found) = finder.find(searched) {
            hits.push(Row {
                number: first + at as u64,
                text: cut_line(line, found),
            });
        }
    }
    let rows = match query.offset {
        None => {
            let from = hits.len().saturating_sub(query.limit);
            hits[from..].to_vec()
        }
        Some(_) => hits[..hits.len().min(query.limit)].to_vec(),
    };
    LinePage {
        rows,
        matches: Some(hits.len() as u64),
        scan_incomplete,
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
