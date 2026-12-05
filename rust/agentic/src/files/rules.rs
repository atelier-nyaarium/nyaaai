//! Rules read under lock.

use nyaaai_contract::shapes::tool::ToolFailure;

use super::refusals;
use super::seen::{SeenRead, SeenView};
use super::text::{ABSENT, Image, Present, image_of, visible_hash};

////////////////////////////////
//  Interfaces & Types

/// Written image; model view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuledImage {
    pub image: Present,
    pub view: SeenView,
}

pub type Ruled = Result<RuledImage, ToolFailure>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditAsk {
    pub file: String,
    pub old_text: String,
    pub new_text: String,
    pub replace_all: bool,
}

////////////////////////////////
//  Functions & Helpers

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn read_of<'a>(
    file: &str,
    before: &'a Image,
    seen: &dyn SeenRead,
    whole: bool,
    scope: Option<&str>,
) -> Result<&'a str, ToolFailure> {
    let Image::Present(present) = before else {
        return Err(refusals::missing(file));
    };
    if !seen.current(file, &present.text, scope) {
        return Err(if seen.read(file, scope) {
            refusals::changed_since_read(file)
        } else {
            refusals::not_read(file)
        });
    }
    if whole && !seen.whole(file, scope) {
        return Err(refusals::partial_read(file));
    }
    Ok(&present.text)
}

/// Writes preserve or establish whole views.
fn kept(
    file: &str,
    written: &Present,
    seen: &dyn SeenRead,
    every_line: bool,
    scope: Option<&str>,
) -> SeenView {
    SeenView {
        hash: visible_hash(&written.text),
        whole: every_line || seen.whole(file, scope),
    }
}

fn ruled(
    file: &str,
    image: Present,
    seen: &dyn SeenRead,
    every_line: bool,
    scope: Option<&str>,
) -> RuledImage {
    let view = kept(file, &image, seen, every_line, scope);
    RuledImage { image, view }
}

/// No-read writes keep only current views.
pub fn view_after(
    file: &str,
    before: &Image,
    written: &Image,
    seen: &dyn SeenRead,
    every_line: bool,
    scope: Option<&str>,
) -> Option<SeenView> {
    let (Image::Present(before), Image::Present(written)) = (before, written) else {
        return None;
    };
    if !seen.current(file, &before.text, scope) {
        return None;
    }
    Some(kept(file, written, seen, every_line, scope))
}

/// Requires a current whole-file read.
pub fn whole_write(
    file: &str,
    text: &str,
    before: &Image,
    seen: &dyn SeenRead,
    max_bytes: usize,
    scope: Option<&str>,
) -> Ruled {
    read_of(file, before, seen, true, scope)?;
    let made = image_of(file, text, before, max_bytes)?;
    Ok(ruled(file, made, seen, true, scope))
}

/// Requires a current read; matches LF-normalized text.
pub fn exact_edit(
    ask: &EditAsk,
    before: &Image,
    seen: &dyn SeenRead,
    max_bytes: usize,
    scope: Option<&str>,
) -> Ruled {
    let text = lf(read_of(&ask.file, before, seen, false, scope)?);
    let from = lf(&ask.old_text);
    let to = lf(&ask.new_text);
    if from == to {
        return Err(refusals::edit_no_change(&ask.file));
    }
    // Matches are non-overlapping.
    let count = text.matches(from.as_str()).count();
    if count == 0 {
        return Err(refusals::edit_not_found(&ask.file));
    }
    if count > 1 && !ask.replace_all {
        return Err(refusals::edit_not_unique(&ask.file, count));
    }
    // Refuse huge results unbuilt. Near misses get `image_of`'s exact size.
    let grown = text.len().saturating_add(count.saturating_mul(to.len())) - count * from.len();
    if grown > max_bytes.saturating_mul(2) {
        return Err(refusals::text_too_large(
            &ask.file,
            grown as u64,
            max_bytes as u64,
        ));
    }
    let made = image_of(&ask.file, &text.replace(&from, &to), before, max_bytes)?;
    Ok(ruled(&ask.file, made, seen, false, scope))
}

/// Requires an existing, current read.
pub fn removal(
    file: &str,
    before: &Image,
    seen: &dyn SeenRead,
    scope: Option<&str>,
) -> Option<ToolFailure> {
    read_of(file, before, seen, false, scope).err()
}

/// Absent baseline, whole view.
pub fn creation(file: &str, text: &str, max_bytes: usize) -> Ruled {
    let image = image_of(file, text, &ABSENT, max_bytes)?;
    let view = SeenView {
        hash: visible_hash(&image.text),
        whole: true,
    };
    Ok(RuledImage { image, view })
}
