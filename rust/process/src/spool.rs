//! Capped process output, read by cursor.

use std::collections::VecDeque;
use std::sync::Mutex;

use crate::threads::lock;

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stream {
    Out,
    Err,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoolPart {
    pub stream: Stream,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpoolRead {
    /// Arrival order; one stream's neighbours joined.
    pub parts: Vec<SpoolPart>,
    /// Offset past the last byte answered.
    pub next: u64,
    /// Bytes between the cursor and the first byte answered.
    pub dropped: u64,
}

impl SpoolRead {
    /// Streams merged.
    pub fn text(&self) -> String {
        self.parts.iter().map(|part| part.text.as_str()).collect()
    }
}

/// Where a process's output goes.
pub trait Sink: Send + Sync {
    fn push(&self, stream: Stream, bytes: &[u8]);
    fn finish(&self, stream: Stream);
}

struct Chunk {
    stream: Stream,
    text: String,
}

/// Offsets count stored bytes, from the first byte of output. Invalid bytes are stored as U+FFFD.
pub struct Spool {
    cap_bytes: usize,
    chunks: VecDeque<Chunk>,
    from: u64,
    to: u64,
    feeds: u64,
    shed_feeds: u64,
    /// The last byte is no line feed.
    open: bool,
    /// A line lost its start and its end has not come: the rest of it is dropped as it comes.
    cut: bool,
    /// Each stream's unfinished character.
    pending: [Vec<u8>; 2],
}

////////////////////////////////
//  Constants

/// Every read holds a character.
const MIN_READ: usize = 4;

////////////////////////////////
//  Functions & Helpers

/// First character start at or after `at`.
fn start_from(text: &str, at: usize) -> usize {
    let mut start = at;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    start
}

/// Last character start at or before `at`.
fn start_up_to(text: &str, at: usize) -> usize {
    let mut start = at;
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    start
}

fn line_feeds(text: &str) -> u64 {
    text.bytes().filter(|byte| *byte == b'\n').count() as u64
}

/// Decoded text and an unfinished tail.
fn lossy(bytes: &[u8]) -> (String, Vec<u8>) {
    let mut text = String::new();
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(valid) => {
                text.push_str(valid);
                return (text, Vec::new());
            }
            Err(error) => {
                let (valid, after) = rest.split_at(error.valid_up_to());
                text.push_str(&String::from_utf8_lossy(valid));
                let Some(bad) = error.error_len() else {
                    return (text, after.to_vec());
                };
                text.push('\u{FFFD}');
                rest = &after[bad..];
            }
        }
    }
}

////////////////////////////////
//  Classes

impl Spool {
    pub fn new(cap_bytes: usize) -> Self {
        Self {
            cap_bytes,
            chunks: VecDeque::new(),
            from: 0,
            to: 0,
            feeds: 0,
            shed_feeds: 0,
            open: false,
            cut: false,
            pending: [Vec::new(), Vec::new()],
        }
    }

    /// Offset of the first kept byte.
    pub fn start(&self) -> u64 {
        self.from
    }

    /// Offset past the last byte.
    pub fn end(&self) -> u64 {
        self.to
    }

    /// Lines so far, an unfinished last one counted.
    pub fn lines(&self) -> u64 {
        self.feeds + u64::from(self.open)
    }

    /// Whole lines among the dropped bytes, the line still under a cut counted once.
    pub fn dropped_lines(&self) -> u64 {
        self.shed_feeds + u64::from(self.cut)
    }

    pub fn push(&mut self, stream: Stream, bytes: &[u8]) {
        let mut held = std::mem::take(&mut self.pending[stream as usize]);
        held.extend_from_slice(bytes);
        let (text, rest) = lossy(&held);
        self.pending[stream as usize] = rest;
        self.add(stream, text);
    }

    pub fn finish(&mut self, stream: Stream) {
        if !std::mem::take(&mut self.pending[stream as usize]).is_empty() {
            self.add(stream, '\u{FFFD}'.to_string());
        }
    }

    /// At least one character; never part of one.
    pub fn read(&self, cursor: u64, max_bytes: usize) -> SpoolRead {
        let mut at = cursor.clamp(self.from, self.to);
        let mut left = max_bytes.max(MIN_READ);
        let mut first = None;
        let mut parts: Vec<SpoolPart> = Vec::new();
        let mut offset = self.from;
        for Chunk { stream, text } in &self.chunks {
            let end = offset + text.len() as u64;
            if end > at {
                let begin = start_from(text, (at - offset) as usize);
                let most = text.len().min(begin.saturating_add(left));
                let stop = if most < text.len() {
                    start_up_to(text, most)
                } else {
                    most
                };
                if stop > begin {
                    first.get_or_insert(offset + begin as u64);
                    match parts.last_mut() {
                        Some(last) if last.stream == *stream => {
                            last.text.push_str(&text[begin..stop]);
                        }
                        _ => parts.push(SpoolPart {
                            stream: *stream,
                            text: text[begin..stop].to_owned(),
                        }),
                    }
                    left -= stop - begin;
                }
                at = offset + begin.max(stop) as u64;
                if stop < text.len() {
                    break;
                }
            }
            offset = end;
        }
        SpoolRead {
            parts,
            next: at,
            dropped: first.unwrap_or(at).saturating_sub(cursor),
        }
    }

    fn add(&mut self, stream: Stream, text: String) {
        if text.is_empty() {
            return;
        }
        self.to += text.len() as u64;
        self.feeds += line_feeds(&text);
        self.open = !text.ends_with('\n');
        self.chunks.push_back(Chunk { stream, text });
        self.shed();
    }

    /// Drops the head past the cap, then the rest of the line that cut. A line longer than the cap is dropped whole.
    fn shed(&mut self) {
        if self.cut {
            self.cut = !self.drop_line();
        }
        let kept = (self.to - self.from) as usize;
        let Some(over) = kept.checked_sub(self.cap_bytes) else {
            return;
        };
        if over == 0 || self.drop(over) == Some(b'\n') {
            return;
        }
        self.cut = !self.drop_line();
    }

    /// Drops through the first line feed kept, or everything when none is. True when one was.
    fn drop_line(&mut self) -> bool {
        let rest = self.through_feed();
        let count = rest.unwrap_or((self.to - self.from) as usize);
        self.drop(count);
        rest.is_some()
    }

    /// Drops `count` bytes from the head, up to a character's end. Answers the last one dropped.
    fn drop(&mut self, count: usize) -> Option<u8> {
        let mut left = count;
        let mut last = None;
        while left > 0 {
            let Some(head) = self.chunks.front_mut() else {
                break;
            };
            let cut = if head.text.len() <= left {
                head.text.len()
            } else {
                start_from(&head.text, left)
            };
            self.shed_feeds += line_feeds(&head.text[..cut]);
            last = head.text.as_bytes().get(cut - 1).copied();
            if cut == head.text.len() {
                self.chunks.pop_front();
            } else {
                head.text.drain(..cut);
            }
            self.from += cut as u64;
            left = left.saturating_sub(cut);
        }
        last
    }

    /// Bytes up to and with the first line feed kept.
    fn through_feed(&self) -> Option<usize> {
        let mut count = 0;
        for Chunk { text, .. } in &self.chunks {
            if let Some(at) = text.bytes().position(|byte| byte == b'\n') {
                return Some(count + at + 1);
            }
            count += text.len();
        }
        None
    }
}

impl Sink for Mutex<Spool> {
    fn push(&self, stream: Stream, bytes: &[u8]) {
        lock(self).push(stream, bytes);
    }

    fn finish(&self, stream: Stream) {
        lock(self).finish(stream);
    }
}
