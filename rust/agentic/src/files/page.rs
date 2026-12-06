//! Numbered file-text pages.

use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::thread::CallEffectRead;

use super::text::lines_of;

////////////////////////////////
//  Interfaces & Types

/// Empty pages set `to = from - 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLines {
    pub from: usize,
    pub to: usize,
    pub of: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// Number, tab, line.
    pub text: String,
    pub lines: PageLines,
}

////////////////////////////////
//  Constants

/// Default read page size.
pub const READ_LINES: usize = 2000;

////////////////////////////////
//  Functions & Helpers

/// `offset` counts from 1.
fn page_of(all: &[&str], offset: usize, count: usize) -> Page {
    let start = offset.saturating_sub(1).min(all.len());
    let end = start.saturating_add(count).min(all.len());
    let shown = &all[start..end];
    let text = shown
        .iter()
        .enumerate()
        .map(|(at, line)| format!("{}\t{line}", number_text((offset + at) as f64)))
        .collect::<Vec<_>>()
        .join("\n");
    let lines = PageLines {
        from: offset,
        to: offset - 1 + shown.len(),
        of: all.len(),
    };
    Page { text, lines }
}

/// Empty files show; nonempty past-EOF pages do not.
pub fn shows(page: &Page) -> bool {
    page.lines.to >= page.lines.from || page.lines.of == 0
}

/// Read effect span; callers add the hash.
pub fn page_span(file: String, lines: PageLines) -> CallEffectRead {
    CallEffectRead {
        file,
        from: lines.from as f64,
        to: lines.to as f64,
        whole: Some(lines.of == 0 || (lines.from == 1 && lines.to == lines.of)),
        end: (lines.to == lines.of && lines.of > 0).then_some(()),
        hash: None,
        scope: None,
    }
}

/// 1-based `offset`.
pub fn paged(text: &str, offset: usize, limit: usize) -> Page {
    page_of(&lines_of(text), offset, limit)
}

/// Largest fitting page; one-line minimum; requires monotone `fits`.
pub fn fitted_page(
    text: &str,
    offset: usize,
    limit: usize,
    fits: &mut dyn FnMut(&Page) -> bool,
) -> Page {
    let all = lines_of(text);
    let whole = page_of(&all, offset, limit);
    let most = (whole.lines.to + 1).saturating_sub(whole.lines.from);
    if most <= 1 || fits(&whole) {
        return whole;
    }
    // Low fits (or is one); high fails.
    let mut low = 1;
    let mut high = most;
    while high - low > 1 {
        let middle = low + (high - low) / 2;
        if fits(&page_of(&all, offset, middle)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    page_of(&all, offset, low)
}
