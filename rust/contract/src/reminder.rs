//! The sole builder of the reminder tag, and the guard for text that shares a message with one.

use crate::prompts::{agent_mode, reminders_left_out};
use crate::shapes::conversation::AgentMode;
use crate::shapes::reminder::{Reminder, StoredReminder};
use crate::text::text_length;

pub const REMINDER_TAG: &str = "system-reminder";

/// Tag names only a program may open, in ASCII lowercase.
const GUARDED_TAGS: [&str; 3] = ["system-reminder", "system_reminder", "channel"];

const ACT_LINE: &str = "act: now";
const NEXT_LABEL: &str = "next:";

/// Line starts the builder alone may write.
const RESERVED_STARTS: [&str; 2] = ["act:", NEXT_LABEL];

/// Only this module makes one, so other text cannot pass as a block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReminderBlock(String);

impl ReminderBlock {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<&StoredReminder> for Reminder {
    fn from(held: &StoredReminder) -> Self {
        Self {
            key: held.key.clone(),
            act: held.act,
            next: held.next.clone(),
            lines: held.lines.clone(),
            verbatim: held.verbatim,
        }
    }
}

/// A model-bound message in one string.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelMessageParts<'a> {
    /// Attached file contents, sent as they are.
    pub files: Option<&'a str>,
    pub reminders: Option<&'a ReminderBlock>,
    /// The person's words.
    pub body: Option<&'a str>,
}

/// ASCII only, so both languages agree. Rust's `is_ascii_whitespace` leaves out 0x0B.
fn is_space(byte: u8) -> bool {
    byte == b' ' || (0x09..=0x0d).contains(&byte)
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// ASCII case is ignored. `prefix` is lowercase.
fn has_prefix_at(bytes: &[u8], at: usize, prefix: &str) -> bool {
    bytes
        .get(at..at + prefix.len())
        .is_some_and(|held| held.eq_ignore_ascii_case(prefix.as_bytes()))
}

fn skip_spaces(bytes: &[u8], at: usize) -> usize {
    let mut index = at;
    while bytes.get(index).copied().is_some_and(is_space) {
        index += 1;
    }
    index
}

/// Whether a guarded tag's name follows the `<` before `at`, opening or closing.
fn guarded_tag_at(bytes: &[u8], at: usize, tags: &[&str]) -> bool {
    let mut index = skip_spaces(bytes, at);
    if bytes.get(index) == Some(&b'/') {
        index = skip_spaces(bytes, index + 1);
    }
    tags.iter().any(|word| {
        has_prefix_at(bytes, index, word)
            && !bytes
                .get(index + word.len())
                .copied()
                .is_some_and(is_name_byte)
    })
}

/// Rewrites a forged tag's `<` so it reads as text, for the given tag names.
pub fn neutralize_tags(text: &str, tags: &[&str]) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'<' && guarded_tag_at(bytes, at + 1, tags) {
            out.push_str(&text[from..at]);
            out.push_str("&lt;");
            from = at + 1;
        }
    }
    out.push_str(&text[from..]);
    out
}

/// Rewrites a forged tag's `<` so it reads as text. For text that shares a message with a block.
pub fn neutralize_markup(text: &str) -> String {
    neutralize_tags(text, &GUARDED_TAGS)
}

/// One line: ASCII whitespace runs become one space, and the ends are trimmed.
pub fn collapsed_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for char in text.chars() {
        if char.is_ascii() && is_space(char as u8) {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push(' ');
        }
        gap = false;
        out.push(char);
    }
    out
}

/// A data line cannot pass as the act or next line.
fn data_line(line: &str, verbatim: bool) -> String {
    if verbatim {
        let kept = neutralize_markup(line);
        return if RESERVED_STARTS
            .iter()
            .any(|start| has_prefix_at(kept.as_bytes(), 0, start))
        {
            format!("data: {kept}")
        } else {
            kept
        };
    }
    let flat = neutralize_markup(&collapsed_line(line));
    if RESERVED_STARTS
        .iter()
        .any(|start| has_prefix_at(flat.as_bytes(), 0, start))
    {
        format!("data: {flat}")
    } else {
        flat
    }
}

/// Of items sharing a key, the last alone stays.
pub fn newest_by_key<T>(items: &[T], key: impl Fn(&T) -> Option<&str>) -> Vec<&T> {
    items
        .iter()
        .enumerate()
        .filter(|(at, item)| match key(item) {
            None => true,
            Some(own) => !items[at + 1..].iter().any(|later| key(later) == Some(own)),
        })
        .map(|(_, item)| item)
        .collect()
}

/// Empty without a data line.
pub fn reminder_block(reminder: &Reminder) -> ReminderBlock {
    let verbatim = reminder.verbatim.is_some();
    let made: Vec<String> = reminder
        .lines
        .iter()
        .map(|line| data_line(line, verbatim))
        .collect();
    let data: Vec<String> = if verbatim {
        made
    } else {
        made.into_iter().filter(|line| !line.is_empty()).collect()
    };
    if data.is_empty() {
        return ReminderBlock::default();
    }
    let next = reminder
        .next
        .as_deref()
        .map(|next| neutralize_markup(&collapsed_line(next)))
        .unwrap_or_default();
    let mut lines = Vec::with_capacity(data.len() + 2);
    if reminder.act.is_some() {
        lines.push(ACT_LINE.to_string());
    }
    lines.extend(data);
    if !next.is_empty() {
        lines.push(format!("{NEXT_LABEL} {next}"));
    }
    ReminderBlock(format!(
        "<{REMINDER_TAG}>\n{}\n</{REMINDER_TAG}>",
        lines.join("\n")
    ))
}

/// Plain reminders share one block. One that acts, names a call or is verbatim keeps its own, after it.
pub fn reminder_blocks(reminders: &[Reminder]) -> ReminderBlock {
    let kept = newest_by_key(reminders, |reminder| reminder.key.as_deref());
    let pointed = |reminder: &Reminder| {
        reminder.act.is_some() || reminder.next.is_some() || reminder.verbatim.is_some()
    };
    let plain = reminder_block(&Reminder {
        key: None,
        act: None,
        next: None,
        lines: kept
            .iter()
            .filter(|reminder| !pointed(reminder))
            .flat_map(|reminder| reminder.lines.iter().cloned())
            .collect(),
        verbatim: None,
    });
    let blocks: Vec<ReminderBlock> = std::iter::once(plain)
        .chain(
            kept.iter()
                .filter(|reminder| pointed(reminder))
                .map(|reminder| reminder_block(reminder)),
        )
        .filter(|block| !block.is_empty())
        .collect();
    ReminderBlock(
        blocks
            .iter()
            .map(ReminderBlock::as_str)
            .collect::<Vec<_>>()
            .join("\n\n"),
    )
}

/// A mode's name: ASCII letters, digits, `-` and `_`.
pub fn is_mode_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(is_name_byte)
}

/// A mode's notice. Empty without a line, or with a name that is not one.
pub fn mode_block(mode: &AgentMode) -> ReminderBlock {
    if !is_mode_name(&mode.name) {
        return ReminderBlock::default();
    }
    let data: Vec<String> = mode
        .lines
        .iter()
        .map(|line| data_line(line, false))
        .filter(|line| !line.is_empty())
        .collect();
    if data.is_empty() {
        return ReminderBlock::default();
    }
    ReminderBlock(format!(
        "<{REMINDER_TAG} Agent mode=\"{}\">\n{}\n{}\n</{REMINDER_TAG}>",
        mode.name,
        agent_mode(&mode.name),
        data.join("\n")
    ))
}

/// Whole reminders from the start within `cap`, then a count of the rest. No text is cut.
pub fn capped_reminder_blocks(reminders: &[Reminder], cap: usize) -> ReminderBlock {
    let kept: Vec<Reminder> = newest_by_key(reminders, |reminder| reminder.key.as_deref())
        .into_iter()
        .filter(|reminder| !reminder_block(reminder).is_empty())
        .cloned()
        .collect();
    for shown in (0..=kept.len()).rev() {
        let left = kept.len() - shown;
        let mut held = kept[..shown].to_vec();
        if left > 0 {
            held.push(Reminder {
                key: None,
                act: None,
                next: None,
                lines: vec![reminders_left_out(&left.to_string())],
                verbatim: None,
            });
        }
        let blocks = reminder_blocks(&held);
        if text_length(blocks.as_str()) <= cap {
            return blocks;
        }
    }
    ReminderBlock::default()
}

/// Files, reminders, then the person's words.
pub fn compose_model_message(parts: ModelMessageParts<'_>) -> String {
    let body = parts.body.map(neutralize_markup).unwrap_or_default();
    [
        parts.files.unwrap_or_default(),
        parts
            .reminders
            .map(ReminderBlock::as_str)
            .unwrap_or_default(),
        body.as_str(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n")
}
