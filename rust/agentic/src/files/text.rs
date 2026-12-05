//! Text file images.

use nyaaai_contract::sha256::sha256_hex;
use nyaaai_contract::shapes::tool::ToolFailure;
use nyaaai_contract::text::{strict_utf8, utf8_bytes, utf8_length};

use super::refusals;

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
}

/// Lone CR or mixed LF/CRLF endings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mixed;

/// `text` omits BOM; `hash` includes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Present {
    pub text: String,
    pub hash: String,
    pub bom: bool,
    pub eol: Option<LineEnding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Image {
    Absent,
    Present(Present),
}

pub type Imaged = Result<Image, ToolFailure>;

pub type Made = Result<Present, ToolFailure>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readable {
    pub text: String,
    pub bom: bool,
}

pub type Read = Result<Readable, ToolFailure>;

////////////////////////////////
//  Constants

const BYTE_ORDER_MARK: char = '\u{FEFF}';

const BOM_BYTES: usize = 3;

/// 128-bit hash prefix.
const HASH_LENGTH: usize = 32;

const CR: u8 = 0x0d;
const LF: u8 = 0x0a;

pub const ABSENT: Image = Image::Absent;

/// Default file-size cap.
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;

////////////////////////////////
//  Functions & Helpers

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::Crlf => "\r\n",
        }
    }
}

impl Image {
    pub fn exists(&self) -> bool {
        matches!(self, Self::Present(_))
    }
}

/// One kind of ending, none, or `Mixed`.
pub fn line_ending_of(text: &str) -> Result<Option<LineEnding>, Mixed> {
    let bytes = text.as_bytes();
    let mut crlf = false;
    let mut lf = false;
    let mut at = 0;
    while at < bytes.len() {
        let unit = bytes[at];
        if unit == LF {
            lf = true;
        }
        if unit == CR {
            if bytes.get(at + 1) != Some(&LF) {
                return Err(Mixed);
            }
            crlf = true;
            at += 1;
        }
        at += 1;
    }
    if crlf && lf {
        return Err(Mixed);
    }
    Ok(if crlf {
        Some(LineEnding::Crlf)
    } else if lf {
        Some(LineEnding::Lf)
    } else {
        None
    })
}

/// Replaces CRLF, CR, and LF when set.
pub fn with_ending(text: &str, ending: Option<LineEnding>) -> String {
    let Some(ending) = ending else {
        return text.to_owned();
    };
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    let mut at = 0;
    while at < bytes.len() {
        let unit = bytes[at];
        if unit == CR || unit == LF {
            out.push_str(&text[from..at]);
            out.push_str(ending.as_str());
            if unit == CR && bytes.get(at + 1) == Some(&LF) {
                at += 1;
            }
            from = at + 1;
        }
        at += 1;
    }
    out.push_str(&text[from..]);
    out
}

/// Empty text has no lines; trailing endings add none.
pub fn lines_of(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut lines = Vec::new();
    let mut from = 0;
    for (at, unit) in bytes.iter().enumerate() {
        if *unit != LF {
            continue;
        }
        let end = if at > from && bytes[at - 1] == CR {
            at - 1
        } else {
            at
        };
        lines.push(&text[from..end]);
        from = at + 1;
    }
    if from < text.len() {
        lines.push(&text[from..]);
    }
    lines
}

fn hashed(text: &str) -> String {
    let mut hex = sha256_hex(&utf8_bytes(text));
    hex.truncate(HASH_LENGTH);
    hex
}

/// Hashes content, adding BOM when requested.
pub fn content_hash(text: &str, bom: bool) -> String {
    if bom {
        hashed(&format!("{BYTE_ORDER_MARK}{text}"))
    } else {
        hashed(text)
    }
}

/// Ignores BOM and CRLF changes.
pub fn visible_hash(text: &str) -> String {
    let bare = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    hashed(&bare.replace("\r\n", "\n"))
}

fn image(file: &str, text: String, bom: bool) -> Made {
    let Ok(eol) = line_ending_of(&text) else {
        return Err(refusals::mixed_endings(file));
    };
    let hash = content_hash(&text, bom);
    Ok(Present {
        text,
        hash,
        bom,
        eol,
    })
}

/// Strict UTF-8 within `max_bytes`; drops BOM, rejects NUL, accepts mixed endings.
pub fn readable(file: &str, bytes: &[u8], max_bytes: usize) -> Read {
    if bytes.len() > max_bytes {
        return Err(refusals::too_large(
            file,
            bytes.len() as u64,
            max_bytes as u64,
        ));
    }
    if bytes.contains(&0) {
        return Err(refusals::binary(file));
    }
    let Some(text) = strict_utf8(bytes) else {
        return Err(refusals::not_utf8(file));
    };
    Ok(Readable {
        text: text.to_owned(),
        bom: bytes.starts_with(&[0xef, 0xbb, 0xbf]),
    })
}

/// Missing bytes mean absence; mixed endings fail.
pub fn decode(file: &str, bytes: Option<&[u8]>, max_bytes: usize) -> Imaged {
    let Some(bytes) = bytes else {
        return Ok(ABSENT);
    };
    let read = readable(file, bytes, max_bytes)?;
    image(file, read.text, read.bom).map(Image::Present)
}

/// Matches image line endings.
pub fn reshape(text: &str, like: &Image) -> String {
    match like {
        Image::Present(present) => with_ending(text, present.eol),
        Image::Absent => text.to_owned(),
    }
}

/// Preserves the image's endings and BOM.
pub fn image_of(file: &str, text: &str, like: &Image, max_bytes: usize) -> Made {
    let shaped = reshape(text, like);
    let bom = matches!(like, Image::Present(present) if present.bom);
    if shaped.contains('\0') {
        return Err(refusals::null_character(file));
    }
    let bytes = utf8_length(&shaped) + if bom { BOM_BYTES } else { 0 };
    if bytes > max_bytes {
        return Err(refusals::text_too_large(
            file,
            bytes as u64,
            max_bytes as u64,
        ));
    }
    image(file, shaped, bom)
}

pub fn encode(image: &Present) -> Vec<u8> {
    if image.bom {
        utf8_bytes(&format!("{BYTE_ORDER_MARK}{}", image.text))
    } else {
        utf8_bytes(&image.text)
    }
}
