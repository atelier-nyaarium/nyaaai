//! Tools that changed since the model was shown them: the difference, and the calls the engine answers about it.

use std::sync::LazyLock;

use nyaaai_contract::json::{Object, Value, canonical_json};
use nyaaai_contract::number::number_text;
use nyaaai_contract::shapes::conversation::{ToolAnswer, ToolAnswerResult, ToolListing};
use nyaaai_contract::shapes::reminder::Reminder;
use nyaaai_contract::shapes::thread::CallStatus;
use nyaaai_contract::text::{collapse_space, head_of};

use super::tools::{Listed, refusal};
use crate::prompts::{
    MARK_CHANGED, MARK_NEW, RELOAD_CURRENT, RELOAD_DONE, RELOAD_TOOLS, SEARCH_NAMES, SEARCH_TOOLS,
    TOOL_STALE_NO_RELOAD_FIX, drift_changed, drift_new, drift_removed, search_full, search_line,
    search_marked, search_reload_hint, search_removed, tool_added, tool_changed, tool_removed,
    tool_stale_fix, tools_changed, unknown_tool,
};
use crate::schema_projection::clean_schema;

////////////////////////////////
//  Interfaces & Types

/// The live tools against the shown ones, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drift {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

////////////////////////////////
//  Constants

const SUMMARY_CHARS: usize = 160;

pub static SEARCH_TOOLS_LISTING: LazyLock<ToolListing> = LazyLock::new(|| {
    let names = object(vec![
        ("type", Value::from("array")),
        (
            "items",
            Value::Object(object(vec![("type", Value::from("string"))])),
        ),
        ("description", Value::from(SEARCH_NAMES)),
    ]);
    ToolListing {
        name: "search_tools".to_owned(),
        description: SEARCH_TOOLS.to_owned(),
        input_schema: object(vec![
            ("type", Value::from("object")),
            (
                "properties",
                Value::Object(object(vec![("names", Value::Object(names))])),
            ),
            ("additionalProperties", Value::from(false)),
        ]),
        concurrent: None,
        parks: None,
        restores: None,
        pinned: None,
        searches: Some(()),
        reloads: None,
    }
});

pub static RELOAD_TOOLS_LISTING: LazyLock<ToolListing> = LazyLock::new(|| ToolListing {
    name: "reload_tools".to_owned(),
    description: RELOAD_TOOLS.to_owned(),
    input_schema: object(vec![
        ("type", Value::from("object")),
        ("properties", Value::Object(Object::new())),
        ("additionalProperties", Value::from(false)),
    ]),
    concurrent: None,
    parks: None,
    restores: None,
    pinned: None,
    searches: None,
    reloads: Some(()),
});

/// The listings a consumer mounts for tools that change while a conversation is hot.
pub fn catalog_tools() -> Vec<ToolListing> {
    vec![SEARCH_TOOLS_LISTING.clone(), RELOAD_TOOLS_LISTING.clone()]
}

////////////////////////////////
//  Functions & Helpers

fn object(entries: Vec<(&str, Value)>) -> Object {
    let mut object = Object::new();
    for (key, value) in entries {
        object.insert(key, value);
    }
    object
}

pub fn drift_of(shown: &Listed, live: &Listed) -> Drift {
    let mut drift = Drift::default();
    if std::ptr::eq(shown, live) {
        return drift;
    }
    for tool in live.iter() {
        let name = &tool.listing.name;
        match shown.get(name) {
            None => drift.added.push(name.clone()),
            Some(held) if held.shape != tool.shape => drift.changed.push(name.clone()),
            Some(_) => {}
        }
    }
    for tool in shown.iter() {
        if !live.contains(&tool.listing.name) {
            drift.removed.push(tool.listing.name.clone());
        }
    }
    drift
}

pub fn drifted(drift: &Drift) -> bool {
    !drift.added.is_empty() || !drift.changed.is_empty() || !drift.removed.is_empty()
}

/// A shown tool the model can still call that has the trait, shown and live.
fn callable(shown: &Listed, live: &Listed, has: fn(&ToolListing) -> bool) -> Option<String> {
    shown
        .iter()
        .find(|tool| {
            has(&tool.listing)
                && live
                    .get(&tool.listing.name)
                    .is_some_and(|now| now.shape == tool.shape && has(&now.listing))
        })
        .map(|tool| tool.listing.name.clone())
}

fn reload_of(shown: &Listed, live: &Listed) -> Option<String> {
    callable(shown, live, |listing| listing.reloads.is_some())
}

/// The floating line while the lists differ: each count above zero.
pub fn drift_reminder(shown: &Listed, live: &Listed, drift: &Drift) -> Option<Reminder> {
    let count = |names: &[String]| number_text(names.len() as f64);
    let mut counts = Vec::new();
    if !drift.added.is_empty() {
        counts.push(drift_new(&count(&drift.added)));
    }
    if !drift.changed.is_empty() {
        counts.push(drift_changed(&count(&drift.changed)));
    }
    if !drift.removed.is_empty() {
        counts.push(drift_removed(&count(&drift.removed)));
    }
    if counts.is_empty() {
        return None;
    }
    Some(Reminder {
        key: Some("tools".to_owned()),
        act: None,
        next: callable(shown, live, |listing| listing.searches.is_some()),
        lines: vec![tools_changed(&counts.join(", "))],
        verbatim: None,
    })
}

/// The refusal of a call the shown list no longer answers for: its tool changed, left, or came since.
pub fn stale_refusal(
    name: &str,
    shown: &Listed,
    live: &Listed,
    drift: &Drift,
) -> Option<ToolAnswer> {
    let has = |names: &[String]| names.iter().any(|each| each == name);
    let (code, message) = if has(&drift.changed) {
        ("toolChanged", tool_changed(name))
    } else if has(&drift.removed) {
        ("toolRemoved", tool_removed(name))
    } else if has(&drift.added) {
        ("toolAdded", tool_added(name))
    } else {
        return None;
    };
    let fix = reload_of(shown, live).map_or_else(
        || TOOL_STALE_NO_RELOAD_FIX.to_owned(),
        |reload| tool_stale_fix(&reload),
    );
    Some(refusal(code, message, fix))
}

/// A description's first line of prose.
fn summary_of(description: &str) -> String {
    description
        .split('\n')
        .map(collapse_space)
        .find(|text| !text.is_empty() && !text.starts_with('#'))
        .map(|text| head_of(&text, SUMMARY_CHARS).to_owned())
        .unwrap_or_default()
}

/// The names a search asks for; none asks for every tool.
fn names_of(input: &Value) -> Vec<String> {
    let Value::Object(object) = input else {
        return Vec::new();
    };
    let Some(Value::Array(names)) = object.get("names") else {
        return Vec::new();
    };
    names
        .iter()
        .filter_map(|name| match name {
            Value::String(name) => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The live tools, each on a line; or the named ones in full.
pub fn search_answer(input: &Value, shown: &Listed, live: &Listed, drift: &Drift) -> ToolAnswer {
    let title_of = |name: &str| {
        if drift.added.iter().any(|each| each == name) {
            search_marked(name, MARK_NEW)
        } else if drift.changed.iter().any(|each| each == name) {
            search_marked(name, MARK_CHANGED)
        } else {
            name.to_owned()
        }
    };
    let marked = |name: &str| {
        drift.added.iter().any(|each| each == name) || drift.changed.iter().any(|each| each == name)
    };
    let hint = reload_of(shown, live)
        .filter(|_| !drift.added.is_empty() || !drift.changed.is_empty())
        .map(|reload| search_reload_hint(&reload));
    let names = names_of(input);
    let mut blocks = Vec::new();
    if names.is_empty() {
        // A cut answer keeps its head, so what drifted leads.
        blocks.extend(hint);
        let mut lines = Vec::new();
        if !drift.removed.is_empty() {
            lines.push(search_removed(&drift.removed.join(", ")));
        }
        let (first, rest): (Vec<_>, Vec<_>) =
            live.iter().partition(|tool| marked(&tool.listing.name));
        for tool in first.into_iter().chain(rest) {
            lines.push(search_line(
                &title_of(&tool.listing.name),
                &summary_of(&tool.listing.description),
            ));
        }
        blocks.push(lines.join("\n"));
        return answered(blocks.join("\n\n"));
    }
    for name in &names {
        blocks.push(match live.get(name) {
            None => unknown_tool(name),
            Some(tool) => search_full(
                &title_of(name),
                &tool.listing.description,
                &canonical_json(&Value::Object(clean_schema(&tool.listing.input_schema))),
            ),
        });
    }
    blocks.extend(hint);
    answered(blocks.join("\n\n"))
}

pub fn reload_answer(drift: &Drift) -> ToolAnswer {
    let text = if drifted(drift) {
        RELOAD_DONE
    } else {
        RELOAD_CURRENT
    };
    answered(text.to_owned())
}

fn answered(text: String) -> ToolAnswer {
    ToolAnswer {
        status: CallStatus::Ok,
        effect: None,
        error: None,
        result: ToolAnswerResult {
            text,
            is_error: false,
        },
        slots: None,
    }
}
