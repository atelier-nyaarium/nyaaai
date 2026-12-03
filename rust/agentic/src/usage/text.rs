//! Usage amounts, features and failures as a person reads them.

use nyaaai_contract::number::{fixed_text, number_of_text, number_text, round_half_up};

/// A dot between parts.
const DOT: &str = " \u{b7} ";

fn feature_label(feature: &str) -> Option<&'static str> {
    match feature {
        "chat" => Some("Chat"),
        "analysis" => Some("Analysis"),
        "wand" => Some("Wand"),
        "tester" => Some("Tester"),
        _ => None,
    }
}

fn failure_label(code: &str) -> Option<&'static str> {
    match code {
        "timedOut" => Some("timed out"),
        "schemaMismatch" => Some("schema"),
        "overloaded" => Some("overloaded"),
        "providerOverloaded" => Some("overloaded"),
        "keyMissing" => Some("no key"),
        "keyRejected" => Some("key rejected"),
        "spendLimit" => Some("spend limit"),
        "refused" => Some("refused"),
        "noZdrHost" => Some("no zero-retention host"),
        "modelRetired" => Some("retired"),
        "badRequest" => Some("bad request"),
        "idle" => Some("stalled"),
        "network" => Some("network"),
        "truncated" => Some("cut off"),
        "empty" => Some("empty reply"),
        "stream" => Some("stream error"),
        "error" => Some("error"),
        _ => None,
    }
}

/// ASCII digits only, and not empty.
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// An amount as dollars and cents.
pub fn usd(value: f64) -> String {
    format!("${}", fixed_text(value, 2))
}

/// Four places under a cent. Unpriced is blank.
pub fn spent_text(value: Option<f64>, estimated: bool) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let shown = if value == 0.0 {
        "$0".to_owned()
    } else if value >= 0.01 {
        usd(value)
    } else {
        format!("${}", fixed_text(value, 4))
    };
    format!("{}{}", if estimated { "~" } else { "" }, shown)
}

/// A test's spend.
pub fn cost_text(value: f64, estimated: bool) -> String {
    format!(
        "{}${}",
        if estimated { "about " } else { "" },
        fixed_text(value, 3)
    )
}

/// Millions use decimals; thousands round.
pub fn tokens_text(count: f64) -> String {
    if count >= 1_000_000.0 {
        let fixed = fixed_text(count / 1_000_000.0, 2);
        let read = number_of_text(&fixed).unwrap_or(0.0);
        format!("{}M", number_text(read))
    } else if count >= 1_000.0 {
        format!("{}k", number_text(round_half_up(count / 1_000.0)))
    } else {
        number_text(count)
    }
}

pub fn duration_text(ms: Option<f64>) -> String {
    let Some(ms) = ms else {
        return "-".to_owned();
    };
    if ms < 1000.0 {
        format!("{} ms", number_text(round_half_up(ms)))
    } else {
        format!("{} s", fixed_text(ms / 1000.0, 1))
    }
}

pub fn speed_text(tokens_per_second: Option<f64>) -> String {
    match tokens_per_second {
        Some(speed) => format!("{} t/s", number_text(round_half_up(speed))),
        None => "-".to_owned(),
    }
}

/// A recorded failure: a known code, an HTTP status, or the code itself.
pub fn failure_text(code: &str) -> String {
    if let Some(text) = failure_label(code) {
        return text.to_owned();
    }
    if is_digits(code) {
        format!("HTTP {}", code)
    } else {
        code.to_owned()
    }
}

/// The share that failed, and the most common reason.
pub fn failed_text(failed: u64, rate: f64, reason: Option<&str>) -> String {
    if failed == 0 {
        return "0%".to_owned();
    }
    let reason = match reason {
        Some(code) => format!("{}{}", DOT, failure_text(code)),
        None => String::new(),
    };
    format!("{}%{}", fixed_text(rate * 100.0, 1), reason)
}

/// An unknown feature reads as its id.
pub fn feature_text(feature: &str) -> String {
    feature_label(feature).map_or_else(|| feature.to_owned(), |text| text.to_owned())
}
