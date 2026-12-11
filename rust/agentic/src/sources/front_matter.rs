//! A skill file's front matter: the YAML subset skills use.

use nyaaai_contract::json::Record;
use nyaaai_contract::shapes::sources::{FrontMatter, MatterValue};

/// A scalar and where its line's content ended.
struct Quoted {
    text: String,
    end: usize,
}

const FENCE: &str = "---";

fn is_space(char: char) -> bool {
    char == ' ' || char == '\t'
}

fn indent_of(line: &str) -> usize {
    line.bytes()
        .take_while(|byte| *byte == b' ' || *byte == b'\t')
        .count()
}

fn trimmed(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut from = 0;
    let mut to = bytes.len();
    while from < to && (bytes[from] == b' ' || bytes[from] == b'\t') {
        from += 1;
    }
    while to > from && (bytes[to - 1] == b' ' || bytes[to - 1] == b'\t') {
        to -= 1;
    }
    &text[from..to]
}

fn is_blank(line: &str) -> bool {
    trimmed(line).is_empty()
}

fn is_comment(line: &str) -> bool {
    line.as_bytes().get(indent_of(line)) == Some(&b'#')
}

/// Up to a ` #` comment.
fn uncommented(text: &str) -> &str {
    for (at, char) in text.char_indices() {
        if char == '#' && (at == 0 || text[..at].chars().next_back().is_some_and(is_space)) {
            return trimmed(&text[..at]);
        }
    }
    trimmed(text)
}

fn char_at(text: &str, at: usize) -> Option<char> {
    text.get(at..)?.chars().next()
}

/// A quoted scalar that opens at `from` and closes on the same line.
fn quoted(text: &str, from: usize) -> Option<Quoted> {
    let mark = char_at(text, from)?;
    let mut out = String::new();
    let mut at = from + mark.len_utf8();
    while at < text.len() {
        let char = char_at(text, at)?;
        if mark == '\'' && char == '\'' {
            if char_at(text, at + 1) != Some('\'') {
                return Some(Quoted {
                    text: out,
                    end: at + 1,
                });
            }
            out.push('\'');
            at += 2;
        } else if mark == '"' && char == '"' {
            return Some(Quoted {
                text: out,
                end: at + 1,
            });
        } else if mark == '"' && char == '\\' {
            match char_at(text, at + 1) {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                _ => return None,
            }
            at += 2;
        } else {
            out.push(char);
            at += char.len_utf8();
        }
    }
    None
}

/// One scalar with nothing after it but a comment.
fn scalar(text: &str) -> Option<String> {
    let first = text.chars().next();
    if first != Some('\'') && first != Some('"') {
        return Some(uncommented(text).to_owned());
    }
    let read = quoted(text, 0)?;
    if uncommented(&text[read.end..]).is_empty() {
        Some(read.text)
    } else {
        None
    }
}

/// `[a, "b"]` on one line.
fn flow_list(text: &str) -> Option<Vec<String>> {
    let inner = uncommented(text);
    if !inner.as_bytes().last().is_some_and(|byte| *byte == b']') {
        return None;
    }
    let mut items = Vec::new();
    let mut at = 1;
    let end = inner.len() - 1;
    while at < end {
        while at < end && char_at(inner, at).is_some_and(is_space) {
            at += 1;
        }
        if at >= end {
            break;
        }
        let item;
        let first = char_at(inner, at)?;
        if first == '\'' || first == '"' {
            let read = quoted(inner, at)?;
            if read.end > end {
                return None;
            }
            item = read.text;
            at = read.end;
            while at < end && char_at(inner, at).is_some_and(is_space) {
                at += 1;
            }
        } else {
            let from = at;
            while at < end && char_at(inner, at) != Some(',') {
                let char = char_at(inner, at)?;
                if char == '[' || char == '{' {
                    return None;
                }
                at += char.len_utf8();
            }
            item = trimmed(&inner[from..at]).to_owned();
        }
        if at < end && char_at(inner, at) != Some(',') {
            return None;
        }
        items.push(item);
        at += 1;
    }
    Some(items)
}

/// The lines under a key: blank ones and deeper ones.
fn under(lines: &[String], from: usize) -> usize {
    let mut at = from;
    let mut last = from;
    while at < lines.len() {
        let line = &lines[at];
        if is_blank(line) {
            at += 1;
        } else if indent_of(line) > 0 {
            at += 1;
            last = at;
        } else {
            break;
        }
    }
    last
}

/// A `|` or `>` block, less its trailing blank lines.
fn block(lines: &[String], folded: bool) -> String {
    let Some(first) = lines.iter().find(|line| !is_blank(line)) else {
        return String::new();
    };
    let indent = indent_of(first);
    let mut rows: Vec<String> = lines
        .iter()
        .map(|line| {
            if is_blank(line) {
                String::new()
            } else {
                line[usize::min(indent, indent_of(line))..].to_owned()
            }
        })
        .collect();
    while rows.last().is_some_and(|row| row.is_empty()) {
        rows.pop();
    }
    if !folded {
        return rows.join("\n");
    }
    let mut out = String::new();
    let mut gap = false;
    for row in rows {
        if row.is_empty() {
            out.push('\n');
            gap = true;
        } else {
            if !out.is_empty() && !gap {
                out.push(' ');
            }
            out.push_str(&row);
            gap = false;
        }
    }
    out
}

/// `- item` lines.
fn block_list(lines: &[String]) -> Option<Vec<String>> {
    let mut items = Vec::new();
    for line in lines {
        if is_blank(line) || is_comment(line) {
            continue;
        }
        let at = indent_of(line);
        if line.as_bytes().get(at) != Some(&b'-') {
            return None;
        }
        if line.len() > at + 1 && !line[at + 1..].chars().next().is_some_and(is_space) {
            return None;
        }
        let item = scalar(trimmed(&line[at + 1..]))?;
        items.push(item);
    }
    Some(items)
}

enum KeyValue {
    Value(MatterValue),
    Map,
    Unreadable,
}

/// A key's value from its own line's rest and the lines under it. Undefined: not readable. Null: a map, passed over.
fn key_value(rest: &str, below: &[String]) -> KeyValue {
    let first = below
        .iter()
        .find(|line| !is_blank(line) && !is_comment(line));
    if rest.is_empty() {
        return match first {
            None => KeyValue::Value(MatterValue::Text(String::new())),
            Some(line) if line.as_bytes().get(indent_of(line)) == Some(&b'-') => {
                match block_list(below) {
                    Some(items) => KeyValue::Value(MatterValue::List(items)),
                    None => KeyValue::Unreadable,
                }
            }
            Some(_) => KeyValue::Map,
        };
    }
    let first_char = rest.chars().next().unwrap_or(' ');
    if first_char == '|' || first_char == '>' {
        let style = uncommented(&rest[1..]);
        if !style.is_empty() && style != "-" && style != "+" {
            return KeyValue::Unreadable;
        }
        return KeyValue::Value(MatterValue::Text(block(below, first_char == '>')));
    }
    if first_char == '[' {
        return match first {
            None => match flow_list(rest) {
                Some(items) => KeyValue::Value(MatterValue::List(items)),
                None => KeyValue::Unreadable,
            },
            Some(_) => KeyValue::Unreadable,
        };
    }
    if first_char == '{' {
        let inner = uncommented(rest);
        return if first.is_none() && inner.as_bytes().last() == Some(&b'}') {
            KeyValue::Map
        } else {
            KeyValue::Unreadable
        };
    }
    if first_char == '\'' || first_char == '"' {
        return match first {
            None => match scalar(rest) {
                Some(text) => KeyValue::Value(MatterValue::Text(text)),
                None => KeyValue::Unreadable,
            },
            Some(_) => KeyValue::Unreadable,
        };
    }
    let mut text = uncommented(rest).to_owned();
    for line in below {
        if is_blank(line) || is_comment(line) {
            continue;
        }
        text.push(' ');
        text.push_str(uncommented(line));
    }
    KeyValue::Value(MatterValue::Text(text))
}

/// Undefined: front matter this reader cannot place. A file with none is all body.
pub fn front_matter(source: &str) -> Option<FrontMatter> {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_owned())
        .collect();
    let first_line = lines.first().map(String::as_str).unwrap_or("");
    if trimmed(first_line) != FENCE || first_line.chars().next().is_some_and(is_space) {
        return Some(FrontMatter {
            fields: Record::new(),
            body: text.to_owned(),
        });
    }
    let mut close = 1;
    while close < lines.len() && trimmed(&lines[close]) != FENCE {
        close += 1;
    }
    if close >= lines.len() || lines[close].chars().next().is_some_and(is_space) {
        return None;
    }
    let head = &lines[1..close];
    // A key named twice keeps its last value.
    let mut fields: Record<MatterValue> = Record::new();
    let mut at = 0;
    while at < head.len() {
        let line = &head[at];
        if is_blank(line) || is_comment(line) {
            at += 1;
            continue;
        }
        if indent_of(line) > 0 {
            return None;
        }
        let mut colon = line.len();
        for (byte, char) in line.char_indices() {
            if char == ':'
                && (byte + 1 == line.len() || line[byte + 1..].chars().next().is_some_and(is_space))
            {
                colon = byte;
                break;
            }
        }
        let key = trimmed(&line[..colon]);
        if colon >= line.len()
            || key.is_empty()
            || key.starts_with('-')
            || key.starts_with('\'')
            || key.starts_with('"')
        {
            return None;
        }
        let end = under(head, at + 1);
        let value = key_value(trimmed(&line[colon + 1..]), &head[at + 1..end]);
        match value {
            KeyValue::Unreadable => return None,
            KeyValue::Map => {}
            KeyValue::Value(value) => fields.insert(key, value),
        }
        at = usize::max(end, at + 1);
    }
    Some(FrontMatter {
        fields,
        body: lines[close + 1..].join("\n"),
    })
}
