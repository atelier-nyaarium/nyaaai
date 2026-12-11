//! A session's load, from what its CLI recorded: the input of its last request.

use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::number::{integer_of_text, number_text, round_half_up};
use nyaaai_contract::shapes::sessions::{Load, LoadCount, LoadWindow, ModelWindow, StoreLoad};
use nyaaai_contract::text::utf8_length;

use crate::claude::session_row::{is_boundary, is_true, parse_row, text_of_key};
use crate::handoff_reader::{row_of, rows_of, text_at};
use crate::opencode::compact::{open_code_bytes, open_code_standing};

/// A model whose id starts so, for a CLI that records no window.
pub const WINDOWS: &[(&str, u64)] = &[("claude-", 200_000)];

pub const DEFAULT_WINDOW: u64 = 200_000;

/// A token of an estimate.
const TOKEN_BYTES: f64 = 4.0;

pub const NO_LOAD: StoreLoad = StoreLoad {
    tokens: None,
    model: None,
    window: None,
    bytes: 0,
};

/// Of its window, the load a session compacts at.
pub const LOADED_SHARE: f64 = 0.8;

/// Of its window, what the newest turns keep at a compaction.
pub const KEEP_SHARE: f64 = 0.1;

/// Largest exact double integer.
const SAFE: f64 = 9_007_199_254_740_991.0;

/// A count a record holds; none is 0.
fn count_at(row: Option<&Value>, key: &str) -> u64 {
    let Some(value) = row.and_then(|held| held.get(key)).and_then(Value::as_f64) else {
        return 0;
    };
    let counted = value.is_finite() && value.fract() == 0.0 && value > 0.0 && value <= SAFE;
    if counted { value as u64 } else { 0 }
}

fn with_bytes(mut held: StoreLoad, line: &str) -> StoreLoad {
    held.bytes += utf8_length(line) as u64 + 1;
    held
}

/// A request's count in place of the one held. A window stays only with its model.
fn counted(held: StoreLoad, tokens: u64, model: Option<&str>, window: u64) -> StoreLoad {
    let named = model.or(held.model.as_deref());
    StoreLoad {
        tokens: Some(tokens),
        model: named.map(str::to_owned),
        window: (window > 0).then_some(window),
        bytes: held.bytes,
    }
}

/// One row of a Claude Code session file. A compaction starts again from the count it left.
pub fn claude_row_load(held: StoreLoad, line: &str) -> StoreLoad {
    let Some(row) = parse_row(line) else {
        return with_bytes(held, line);
    };
    if is_boundary(&row) {
        let left = count_at(row.get("compactMetadata"), "postTokens");
        return StoreLoad {
            tokens: (left > 0).then_some(left),
            model: held.model,
            window: None,
            bytes: utf8_length(line) as u64 + 1,
        };
    }
    let next = with_bytes(held, line);
    if text_of_key(&row, "type") != Some("assistant") || is_true(&row, "isSidechain") {
        return next;
    }
    let usage = row.get("message").and_then(|message| message.get("usage"));
    let tokens = count_at(usage, "input_tokens")
        + count_at(usage, "cache_creation_input_tokens")
        + count_at(usage, "cache_read_input_tokens");
    // A row the CLI wrote itself counts nothing.
    if tokens == 0 {
        next
    } else {
        counted(next, tokens, text_at(row.get("message"), "model"), 0)
    }
}

/// One event of a Copilot session. Its input already counts what the cache held.
pub fn copilot_row_load(held: StoreLoad, line: &str) -> StoreLoad {
    let next = with_bytes(held, line);
    let Some(row) = parse_row(line) else {
        return next;
    };
    if text_of_key(&row, "type") != Some("session.usage_record") {
        return next;
    }
    let usage = row.get("data").and_then(|data| data.get("usage"));
    let tokens = count_at(usage, "inputTokens");
    if tokens == 0 {
        next
    } else {
        counted(
            next,
            tokens,
            text_at(usage, "model"),
            count_at(usage, "maxPromptTokens"),
        )
    }
}

/// An OpenCode export, and the models its service lists. Its input leaves out what the cache held.
pub fn open_code_load(text: &str, models: Option<&Value>) -> StoreLoad {
    let parsed = parse_json(text);
    let messages = rows_of(row_of(parsed.as_ref()).and_then(|row| row.get("messages")));
    // A compaction starts again from its summary and the messages it kept.
    let standing = open_code_standing(&messages);
    let bytes = u64::try_from(if standing.at < 0 {
        utf8_length(text)
    } else {
        open_code_bytes(&messages[standing.from..])
    })
    .unwrap_or(u64::MAX);
    let after = usize::try_from(standing.at + 1).unwrap_or(0);
    let Some(last) = messages[after..].iter().rev().find(|message| {
        text_of_key(message, "type") == Some("assistant")
            && count_at(message.get("tokens"), "input") > 0
    }) else {
        return StoreLoad {
            tokens: None,
            model: None,
            window: None,
            bytes,
        };
    };
    let tokens = last.get("tokens");
    let cache = tokens.and_then(|tokens| tokens.get("cache"));
    let provider = text_at(last.get("model"), "providerID");
    let id = text_at(last.get("model"), "id");
    let limit = rows_of(models)
        .into_iter()
        .find(|model| {
            id.is_some()
                && text_of_key(model, "id") == id
                && text_of_key(model, "providerID") == provider
        })
        .and_then(|model| model.get("limit"));
    let name = id.map(|id| match provider {
        Some(provider) => format!("{provider}/{id}"),
        None => id.to_owned(),
    });
    let window = count_at(limit, "input");
    let window = if window > 0 {
        window
    } else {
        count_at(limit, "context")
    };
    counted(
        StoreLoad {
            tokens: None,
            model: None,
            window: None,
            bytes,
        },
        count_at(tokens, "input") + count_at(cache, "read") + count_at(cache, "write"),
        name.as_deref(),
        window,
    )
}

/// The count, else bytes over 4. The window: the host's for the model, the CLI's own, the table's, the default.
pub fn load_of(held: &StoreLoad, windows: &[ModelWindow]) -> Load {
    let model = held.model.as_deref();
    let host = model
        .and_then(|model| windows.iter().find(|entry| entry.model.as_str() == model))
        .map(|entry| entry.window);
    let table = model.and_then(|model| {
        WINDOWS
            .iter()
            .find(|held| model.starts_with(held.0))
            .map(|held| held.1)
    });
    let (window, window_from) = if let Some(host) = host {
        (host, LoadWindow::Host)
    } else if let Some(cli) = held.window {
        (cli, LoadWindow::Cli)
    } else if let Some(table) = table {
        (table, LoadWindow::Table)
    } else {
        (DEFAULT_WINDOW, LoadWindow::Default)
    };
    Load {
        tokens: held
            .tokens
            .unwrap_or_else(|| round_half_up(held.bytes as f64 / TOKEN_BYTES) as u64),
        counted: if held.tokens.is_some() {
            LoadCount::Cli
        } else {
            LoadCount::Estimate
        },
        window,
        window_from,
        model: held.model.clone(),
    }
}

/// Whether a load is at the share of its window a session compacts at.
pub fn is_loaded(tokens: u64, window: u64) -> bool {
    tokens as f64 >= window as f64 * LOADED_SHARE
}

/// The bytes of the newest turns a compaction keeps, for a window.
pub fn keep_bytes_of(window: u64) -> i64 {
    let kept = (window as f64 * KEEP_SHARE).floor() * TOKEN_BYTES;
    integer_of_text(&number_text(kept)).unwrap_or(i64::MAX)
}
