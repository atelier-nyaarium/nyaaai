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

    /// Line feeds so far.
    pub fn lines(&self) -> u64 {
        self.feeds
    }

    /// Line feeds among the dropped bytes.
    pub fn dropped_lines(&self) -> u64 {
        self.shed_feeds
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
                let most = text.len().min(begin + left);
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
        self.chunks.push_back(Chunk { stream, text });
        self.shed();
    }

    /// Drops the head past the cap.
    fn shed(&mut self) {
        let kept = (self.to - self.from) as usize;
        let mut over = kept.saturating_sub(self.cap_bytes);
        while over > 0 {
            let Some(head) = self.chunks.front_mut() else {
                return;
            };
            let cut = if head.text.len() <= over {
                head.text.len()
            } else {
                start_from(&head.text, over)
            };
            self.shed_feeds += line_feeds(&head.text[..cut]);
            if cut == head.text.len() {
                self.chunks.pop_front();
            } else {
                head.text.drain(..cut);
            }
            self.from += cut as u64;
            over = over.saturating_sub(cut);
        }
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
