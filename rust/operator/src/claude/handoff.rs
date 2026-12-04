//! Claude Code sessions as handoffs.

use std::collections::{HashMap, HashSet};
use std::io;

use nyaaai_contract::handoff::{
    Cleaner, Edit, call_input, call_result, is_call_record, paragraphs, turn_texts, whole_input,
};
use nyaaai_contract::json::{Object, Value};
use nyaaai_contract::prompts;
use nyaaai_contract::shapes::handoff::{
    Handoff, HandoffEntry, HandoffEntryAnswer, HandoffEntryCall, HandoffEntryMessage, HandoffMade,
    HandoffRefused, HandoffSource,
};
use nyaaai_contract::text::trim_text;

use crate::handoff_reader::{made_handoff, text_at, unreadable};

use super::session_row::{
    absorbed_text, beside_results, call_parts_of, is_boundary, is_true, parse_row, parts_of,
    result_text, text_of, text_of_key,
};

pub struct ClaudeHandoffOptions<'a> {
    /// The transcript's path.
    pub path: &'a str,
    /// Known secrets; scrubbed from every text.
    pub secrets: &'a [String],
    /// Cleans a message's text.
    pub body_of: Option<Edit<'a>>,
    /// `HANDOFF_MAX_BYTES` when absent.
    pub max_bytes: Option<usize>,
}

/// A made handoff, or why not.
pub type HandoffOutcome = Result<HandoffMade, HandoffRefused>;

struct HeldEntry {
    entry: HandoffEntry,
    /// A call's id.
    id: Option<String>,
    /// The file an edit call names.
    file: Option<String>,
}

struct HeldRow {
    uuid: Option<String>,
    /// Its number, when it begins a turn.
    turn: Option<usize>,
    /// None for an API error.
    entries: Vec<HeldEntry>,
}

struct ResultLine {
    text: String,
    failed: bool,
}

/// The input key that names the file.
const EDIT_TOOLS: &[(&str, &str)] = &[
    ("Write", "file_path"),
    ("Edit", "file_path"),
    ("NotebookEdit", "notebook_path"),
];

const LOCAL_COMMAND: &str = "<command-name>";

const FILE_PARTS: &[&str] = &["image", "document"];

/// A channel carries the person's messages.
const PERSON_ORIGINS: &[&str] = &["human", "channel"];

/// An unclosed block stays.
fn without_blocks(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = String::new();
    let mut from = 0;
    loop {
        let Some(offset) = text[from..].find(&open) else {
            out.push_str(&text[from..]);
            return out;
        };
        let start = from + offset;
        let Some(gap) = text[start..].find(&close) else {
            out.push_str(&text[from..]);
            return out;
        };
        out.push_str(&text[from..start]);
        from = start + gap + close.len();
    }
}

/// Drops system reminders and local command output.
pub fn session_body(text: &str) -> String {
    let said = without_blocks(text, "system-reminder");
    let typed = without_blocks(
        &without_blocks(&said, "local-command-stdout"),
        "local-command-stderr",
    );
    if trim_text(&typed).is_empty() {
        return String::new();
    }
    if said == text {
        text.to_owned()
    } else {
        trim_text(&said).to_owned()
    }
}

fn origin_of(row: &Object) -> Option<&str> {
    text_at(row.get("origin"), "kind").or_else(|| {
        text_at(
            row.get("attachment").and_then(|held| held.get("origin")),
            "kind",
        )
    })
}

fn file_note(part: &Value) -> String {
    match text_at(Some(part), "type") {
        Some(kind) if FILE_PARTS.contains(&kind) => prompts::handoff_left_out(kind),
        _ => String::new(),
    }
}

/// The CLI's own notes have no origin.
fn message_of(row: &Object) -> Option<String> {
    if text_of_key(row, "type") != Some("user") {
        return absorbed_text(row);
    }
    let text = beside_results(row, &file_note);
    let own = is_true(row, "isMeta") && origin_of(row).is_none();
    if own && !is_call_record(text.as_deref().unwrap_or("")) {
        None
    } else {
        text
    }
}

/// A row's message, when a person sent it.
pub(crate) fn person_text(row: &Object) -> Option<String> {
    let said = message_of(row)?;
    if is_call_record(&said) || said.starts_with(LOCAL_COMMAND) {
        return None;
    }
    if !PERSON_ORIGINS.contains(&origin_of(row).unwrap_or("human")) {
        return None;
    }
    let body = session_body(&said);
    let text = trim_text(&body);
    (!text.is_empty()).then(|| text.to_owned())
}

fn answers_of(row: &Object, clean: Edit<'_>, whole: bool) -> Vec<HeldEntry> {
    let input_of = if whole { whole_input } else { call_input };
    let mut out = Vec::new();
    if let Some(Value::String(content)) = row.get("message").and_then(|held| held.get("content")) {
        // Plain text is one part.
        if trim_text(content).is_empty() {
            return out;
        }
        out.push(HeldEntry {
            entry: HandoffEntry::Answer(HandoffEntryAnswer {
                text: clean(content),
            }),
            id: None,
            file: None,
        });
        return out;
    }
    for part in parts_of(row) {
        let text = if part.get("type").and_then(Value::as_str) == Some("text") {
            part.get("text").and_then(Value::as_str).unwrap_or("")
        } else {
            ""
        };
        if !trim_text(text).is_empty() {
            out.push(HeldEntry {
                entry: HandoffEntry::Answer(HandoffEntryAnswer { text: clean(text) }),
                id: None,
                file: None,
            });
            continue;
        }
        let opened = part.get("type").and_then(Value::as_str) == Some("tool_use")
            && part.get("id").and_then(Value::as_str).is_some();
        if !opened {
            continue;
        }
        let name = part.get("name").and_then(Value::as_str).unwrap_or("");
        let key = EDIT_TOOLS
            .iter()
            .find(|(held, _)| *held == name)
            .map(|(_, key)| *key);
        let file = key.and_then(|key| text_at(part.get("input"), key));
        let id = part.get("id").and_then(Value::as_str).unwrap_or("");
        out.push(HeldEntry {
            entry: HandoffEntry::Call(HandoffEntryCall {
                name: clean(name),
                input: input_of(part.get("input"), clean),
                result: None,
            }),
            id: Some(id.to_owned()),
            file: file.map(clean),
        });
    }
    out
}

struct SummaryRow {
    uuid: String,
    text: String,
}

/// What stands since the last compaction.
struct Standing<'a> {
    clean: Edit<'a>,
    body_of: Edit<'a>,
    /// Cuts no input or result short.
    whole: bool,
    held: Vec<HeldRow>,
    results: HashMap<String, ResultLine>,
    turns: usize,
    /// Turns begun at or above each row.
    places: HashMap<String, usize>,
    summed: bool,
    /// Newest first; a compaction may keep one.
    summaries: Vec<SummaryRow>,
}

struct Ended {
    summary: Option<String>,
    entries: Vec<HandoffEntry>,
    files: Vec<String>,
    unfinished: bool,
}

impl<'a> Standing<'a> {
    fn new(clean: Edit<'a>, body_of: Edit<'a>, whole: bool) -> Self {
        Self {
            clean,
            body_of,
            whole,
            held: Vec::new(),
            results: HashMap::new(),
            turns: 0,
            places: HashMap::new(),
            summed: false,
            summaries: Vec::new(),
        }
    }

    fn read(&mut self, row: &Object) {
        let bounds = is_boundary(row);
        if bounds {
            self.compact(row);
        }
        let parent = text_of_key(row, "parentUuid").unwrap_or("");
        let root = row.get("parentUuid").is_some_and(Value::is_null) && !bounds;
        let above = if root {
            0
        } else {
            self.places.get(parent).copied().unwrap_or(self.turns)
        };
        // A row that adds nothing stands with its parent.
        let place = if self.adds(row, above) {
            self.turns
        } else {
            above
        };
        if let Some(uuid) = text_of_key(row, "uuid") {
            self.places.insert(uuid.to_owned(), place);
        }
    }

    /// Keeps the preserved rows, in order.
    fn compact(&mut self, row: &Object) {
        let uuids = row
            .get("compactMetadata")
            .and_then(|meta| meta.get("preservedMessages"))
            .and_then(|held| held.get("uuids"));
        let listed: Vec<String> = match uuids {
            Some(Value::Array(ids)) => ids
                .iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        let mut above: HashMap<Option<String>, HeldRow> = HashMap::new();
        for kept in self.held.drain(..) {
            above.insert(kept.uuid.clone(), kept);
        }
        self.turns = 0;
        self.places = HashMap::new();
        self.summaries.retain(|held| listed.contains(&held.uuid));
        self.summed = false;
        let mut seen: HashSet<String> = HashSet::new();
        for uuid in listed {
            if !seen.insert(uuid.clone()) {
                continue;
            }
            if let Some(mut kept) = above.remove(&Some(uuid.clone())) {
                if kept.turn.is_some() {
                    self.turns += 1;
                    kept.turn = Some(self.turns);
                }
                self.held.push(kept);
            }
            self.places.insert(uuid, self.turns);
        }
        let calls: HashSet<String> = self
            .held
            .iter()
            .flat_map(|kept| kept.entries.iter().filter_map(|held| held.id.clone()))
            .collect();
        self.results.retain(|id, _| calls.contains(id));
    }

    /// Whether the row is part of the conversation.
    fn adds(&mut self, row: &Object, above: usize) -> bool {
        let uuid = text_of_key(row, "uuid").map(str::to_owned);
        let clean = self.clean;
        if is_true(row, "isCompactSummary") {
            if let Some(text) = text_of(row)
                && !self.summed
            {
                let held = SummaryRow {
                    uuid: uuid.unwrap_or_default(),
                    text: clean(&text),
                };
                self.summaries.insert(0, held);
                self.summed = true;
            }
            return false;
        }
        if text_of_key(row, "type") == Some("assistant") {
            let failed = is_true(row, "isApiErrorMessage");
            let written = !failed && text_at(row.get("message"), "model") != Some("<synthetic>");
            let entries = if written {
                answers_of(row, clean, self.whole)
            } else {
                Vec::new()
            };
            if failed || !entries.is_empty() {
                self.held.push(HeldRow {
                    uuid,
                    turn: None,
                    entries,
                });
            }
            return true;
        }
        let answered = call_parts_of(row).answered;
        let answers = !answered.is_empty();
        for part in answered {
            let text = result_text(part, &file_note);
            let id = part
                .get("tool_use_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            self.results.insert(
                id.to_owned(),
                ResultLine {
                    text: if self.whole {
                        clean(&text)
                    } else {
                        call_result(&text, clean)
                    },
                    failed: part.get("is_error").and_then(Value::as_bool) == Some(true),
                },
            );
        }

        let Some(said) = message_of(row) else {
            return answers;
        };
        let body = if is_call_record(&said) {
            said
        } else {
            (self.body_of)(&said)
        };
        let text = clean(&body);
        if trim_text(&text).is_empty() {
            return answers || self.drops_command(text_of_key(row, "parentUuid"));
        }
        let begins = text_of_key(row, "type") == Some("user") && !answers;
        if begins {
            self.begin(above);
        }
        let time = text_of_key(row, "timestamp").map(str::to_owned);
        let origin = origin_of(row).map(clean);
        let entry = HandoffEntry::Message(HandoffEntryMessage { text, time, origin });
        self.held.push(HeldRow {
            uuid,
            turn: if begins { Some(self.turns) } else { None },
            entries: vec![HeldEntry {
                entry,
                id: None,
                file: None,
            }],
        });
        true
    }

    /// Drops the turns begun below the new one's.
    fn begin(&mut self, above: usize) {
        if above < self.turns {
            let next = Some(above + 1);
            if let Some(from) = self.held.iter().position(|kept| kept.turn == next) {
                self.held.truncate(from);
            }
            self.turns = above;
        }
        self.turns += 1;
    }

    /// A local command goes with its output.
    fn drops_command(&mut self, parent: Option<&str>) -> bool {
        let Some(last) = self.held.last() else {
            return false;
        };
        if last.turn.is_none() {
            return false;
        }
        let Some(uuid) = last.uuid.as_deref() else {
            return false;
        };
        if Some(uuid) != parent {
            return false;
        }
        let asked = last.entries.first().map(|held| &held.entry);
        let asked = match asked {
            Some(HandoffEntry::Message(held)) => held.text.starts_with(LOCAL_COMMAND),
            _ => false,
        };
        if !asked {
            return false;
        }
        self.held.pop();
        self.turns -= 1;
        true
    }

    fn end(&self) -> Ended {
        let mut files: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut entries: Vec<HandoffEntry> = Vec::new();
        for kept in &self.held {
            for held in &kept.entries {
                let result = held.id.as_ref().and_then(|id| self.results.get(id));
                if let (HandoffEntry::Call(call), Some(result)) = (&held.entry, result) {
                    if let Some(file) = &held.file
                        && !result.failed
                        && seen.insert(file.clone())
                    {
                        files.push(file.clone());
                    }
                    let mut filled = call.clone();
                    filled.result = Some(result.text.clone());
                    entries.push(HandoffEntry::Call(filled));
                    continue;
                }
                entries.push(held.entry.clone());
            }
        }
        let unfinished = match self.held.last() {
            None => false,
            Some(kept) => !matches!(
                kept.entries.last().map(|held| &held.entry),
                Some(HandoffEntry::Answer(_))
            ),
        };
        let summaries: Vec<String> = self
            .summaries
            .iter()
            .map(|held| held.text.clone())
            .collect();
        Ended {
            summary: (!summaries.is_empty()).then(|| paragraphs(&summaries)),
            entries,
            files,
            unfinished,
        }
    }
}

struct SessionRead {
    session_id: Option<String>,
    version: Option<String>,
    ended: Ended,
}

/// None when a row that stands is damaged.
fn read_session<I>(lines: I, mut standing: Standing<'_>) -> io::Result<Option<SessionRead>>
where
    I: IntoIterator<Item = io::Result<String>>,
{
    let mut session_id: Option<String> = None;
    let mut version: Option<String> = None;
    let mut damaged = false;

    for line in lines {
        let line = line?;
        if line.is_empty() {
            continue;
        }
        let row = parse_row(&line);
        if row.is_none() {
            damaged = true;
        }
        let Some(row) = row else {
            continue;
        };
        if is_true(&row, "isSidechain") {
            continue;
        }
        if is_boundary(&row) {
            damaged = false;
        }
        if let Some(held) = text_of_key(&row, "sessionId") {
            session_id = Some(held.to_owned());
        }
        if let Some(held) = text_of_key(&row, "version") {
            version = Some(held.to_owned());
        }
        standing.read(&row);
    }

    Ok((!damaged).then(|| SessionRead {
        session_id,
        version,
        ended: standing.end(),
    }))
}

/// The summary and the rows kept beside it, uncut; none when one is damaged.
pub fn folded_claude<I>(lines: I) -> io::Result<Option<String>>
where
    I: IntoIterator<Item = io::Result<String>>,
{
    let as_is = |text: &str| text.to_owned();
    let held = read_session(lines, Standing::new(&as_is, &session_body, true))?;
    Ok(held.map(|held| {
        let mut texts = vec![held.ended.summary.unwrap_or_default()];
        texts.extend(turn_texts(&held.ended.entries));
        paragraphs(&texts)
    }))
}

/// What a session file holds since its last compaction.
pub fn handoff_of_claude<I>(
    lines: I,
    options: &ClaudeHandoffOptions<'_>,
) -> io::Result<HandoffOutcome>
where
    I: IntoIterator<Item = io::Result<String>>,
{
    let cleaner = Cleaner::new(options.secrets);
    let clean = |text: &str| cleaner.edit(text);
    let default_body: Edit<'_> = &session_body;
    let body_of = options.body_of.unwrap_or(default_body);
    let Some(held) = read_session(lines, Standing::new(&clean, body_of, false))? else {
        return Ok(Err(unreadable()));
    };
    let ended = held.ended;
    let from = HandoffSource {
        cli: "Claude Code".to_owned(),
        session_id: held.session_id,
        version: held.version,
        path: Some(clean(options.path)),
    };
    let handoff = Handoff {
        from,
        summary: ended.summary,
        entries: ended.entries,
        files: ended.files,
        left: 0,
        unfinished: ended.unfinished,
    };
    Ok(made_handoff(handoff, &clean, options.max_bytes))
}
