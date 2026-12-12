//! Cached front invalidation.

use nyaaai_contract::fingerprint::fingerprint;
use nyaaai_contract::json::{Value, canonical_json};
use nyaaai_contract::prompts::REMINDER_RULE;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::conversation::{AgentMode, ConversationOptions};
use nyaaai_contract::shapes::reminder::PinnedItem;
use nyaaai_contract::shapes::step::{
    CanonicalRequestCache, CanonicalRequestCacheKind, CanonicalRequestSchema, ToolSpec,
};
use nyaaai_contract::shapes::thread::{FrontSentEntry, KnownEntry, Thread};

use super::tools::{Listed, tool_specs, tools_of};
use crate::prompts::{SYSTEM_PROSE, SYSTEM_TOOLS, prompt_section};
use crate::thread::entries::{
    entry_id, entry_run, is_known, known_entries, rewound_runs, standing_of,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColdReason {
    First,
    Reload,
    Rewritten,
    Fixed,
    Expired,
    Unmatched,
}

impl ColdReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Reload => "reload",
            Self::Rewritten => "rewritten",
            Self::Fixed => "fixed",
            Self::Expired => "expired",
            Self::Unmatched => "unmatched",
        }
    }
}

/// Frozen at a cold point; calls check against it.
pub struct Front {
    pub system: Vec<String>,
    pub tools: Vec<ToolSpec>,
    pub listed: Listed,
}

/// Last cold-point record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandingFront {
    /// Whole front as sent.
    pub hash: String,
    /// Fixed front fields: model, route, cache, answer schema.
    pub fixed: String,
    pub lifetime_ms: u64,
    pub at: u64,
}

/// Cached prefix state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontRecord {
    pub standing: Option<StandingFront>,
    /// History changed after the front was sent.
    pub rewritten: bool,
    /// Last step using front.
    pub last_step_at: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub struct ColdInput<'a> {
    pub standing: Option<&'a StandingFront>,
    pub rewritten: bool,
    pub last_step_at: Option<u64>,
    pub now: u64,
    /// Live fixed fields.
    pub fixed: &'a str,
    /// Held/live front fingerprints.
    pub held: Option<&'a str>,
    pub live: &'a str,
    pub reload: bool,
}

/// Explicit cache marks without TTL expire sooner.
const SHORT_LIFETIME_MS: u64 = 300_000;
const LONG_LIFETIME_MS: u64 = 3_600_000;

/// Longer TTLs avoid early cache rereads.
pub const DEFAULT_CACHE_LIFETIME_MS: u64 = LONG_LIFETIME_MS;

/// A pinned item as the top holds it.
pub fn pinned_text(item: &PinnedItem) -> String {
    let lines: Vec<&str> = item
        .lines
        .iter()
        .map(String::as_str)
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

/// The pinned items no mode item shares a key with.
pub fn loose_pinned(mode: Option<&AgentMode>, pinned: &[PinnedItem]) -> Vec<PinnedItem> {
    let kept = mode.map_or(&[][..], |mode| mode.kept.as_slice());
    pinned
        .iter()
        .filter(|item| !kept.iter().any(|held| held.key == item.key))
        .cloned()
        .collect()
}

/// Mode items first, then loose pinned items.
pub fn top_of(mode: Option<&AgentMode>, pinned: &[PinnedItem]) -> Vec<PinnedItem> {
    let kept = mode.map_or(&[][..], |mode| mode.kept.as_slice());
    kept.iter()
        .cloned()
        .chain(loose_pinned(mode, pinned))
        .collect()
}

/// Sections, rules, reminder legend, then the top.
pub fn system_of(options: &ConversationOptions) -> Vec<String> {
    let own = match &options.sections {
        None => vec![SYSTEM_PROSE.to_owned(), SYSTEM_TOOLS.to_owned()],
        Some(sections) => sections
            .iter()
            .map(|section| prompt_section(&section.title, &section.body))
            .collect(),
    };
    let rules = options
        .rules
        .iter()
        .map(|rule| prompt_section(&rule.title, &rule.body));
    let legend = options.reminders.map(|()| REMINDER_RULE.to_owned());
    let top = top_of(
        options.mode.as_ref(),
        options.pinned.as_deref().unwrap_or(&[]),
    );
    own.into_iter()
        .chain(rules)
        .chain(legend)
        .chain(top.iter().map(pinned_text).filter(|text| !text.is_empty()))
        .collect()
}

pub fn front_of(options: &ConversationOptions) -> Front {
    Front {
        system: system_of(options),
        tools: tool_specs(&options.tools),
        listed: tools_of(&options.tools),
    }
}

/// Explicit, inferred, then default lifetime.
pub fn cache_lifetime_ms(ask: &CanonicalRequestCache, found_ms: Option<u64>) -> u64 {
    if ask.kind == CanonicalRequestCacheKind::Explicit {
        return if ask.ttl.is_some() {
            LONG_LIFETIME_MS
        } else {
            SHORT_LIFETIME_MS
        };
    }
    found_ms.unwrap_or(DEFAULT_CACHE_LIFETIME_MS)
}

/// Model, route, cache, and answer schema.
pub fn fixed_fingerprint(
    model: &str,
    cache: &CanonicalRequestCache,
    schema: Option<&CanonicalRequestSchema>,
    route: &str,
    lifetime_ms: u64,
) -> String {
    let mut parts = vec![
        model.to_owned(),
        route.to_owned(),
        cache.kind.as_str().to_owned(),
        lifetime_ms.to_string(),
    ];
    if let Some(schema) = schema {
        let json = canonical_json(&Value::Object(schema.json.clone()));
        parts.extend([schema.name.clone(), json]);
    }
    fingerprint(&parts)
}

pub fn front_fingerprint(front: &Front, fixed: &str) -> String {
    let tools = Value::Array(front.tools.iter().map(Shape::encode).collect());
    let mut parts = vec![fixed.to_owned(), canonical_json(&tools)];
    parts.extend(front.system.iter().cloned());
    fingerprint(&parts)
}

/// Tracks covered summaries and active runs before `through`.
pub fn history_shape(thread: &Thread, through: Option<&str>) -> String {
    let standing = standing_of(thread);
    let rewound = rewound_runs(thread);
    let mut runs: Vec<&str> = Vec::new();
    for entry in thread
        .entries
        .iter()
        .filter(|entry| is_known(entry).is_some())
    {
        if through.is_some() && entry_id(entry) == through {
            break;
        }
        let Some(run) = entry_run(entry) else {
            continue;
        };
        let covered = standing.covers.runs.iter().any(|held| held == run);
        if !rewound.contains(run) && !covered && !runs.contains(&run) {
            runs.push(run);
        }
    }
    let mut parts = vec![
        standing
            .summary
            .as_ref()
            .map(|summary| summary.id.clone())
            .unwrap_or_default(),
        canonical_json(&standing.covers.encode()),
    ];
    parts.extend(runs.into_iter().map(str::to_owned));
    fingerprint(&parts)
}

/// Whole-millisecond record times.
fn ms(value: f64) -> u64 {
    value as u64
}

/// Rewound sent fronts are ignored; earlier steps still count.
pub fn front_record(thread: &Thread) -> FrontRecord {
    let rewound = rewound_runs(thread);
    let mut standing: Option<&FrontSentEntry> = None;
    let mut last_step_at: Option<u64> = None;
    let mut sending = false;
    for entry in known_entries(thread) {
        match entry {
            KnownEntry::Step(step) if sending => {
                let at = ms(step.at);
                last_step_at = Some(last_step_at.map_or(at, |held| held.max(at)));
            }
            KnownEntry::FrontSent(sent) => {
                sending = !rewound.contains(sent.run_id.as_str());
                if sending {
                    standing = Some(sent);
                    last_step_at = None;
                }
            }
            _ => {}
        }
    }
    let Some(sent) = standing else {
        return FrontRecord {
            standing: None,
            rewritten: false,
            last_step_at,
        };
    };
    FrontRecord {
        standing: Some(StandingFront {
            hash: sent.front.clone(),
            fixed: sent.fixed.clone(),
            lifetime_ms: ms(sent.lifetime_ms),
            at: ms(sent.at),
        }),
        rewritten: sent.history != history_shape(thread, Some(&sent.id)),
        last_step_at,
    }
}

/// Hot reuse requires a matching held or live fingerprint.
pub fn cold_reason(input: ColdInput<'_>) -> Option<ColdReason> {
    let Some(standing) = input.standing else {
        return Some(ColdReason::First);
    };
    if input.reload {
        return Some(ColdReason::Reload);
    }
    if input.rewritten {
        return Some(ColdReason::Rewritten);
    }
    if input.fixed != standing.fixed {
        return Some(ColdReason::Fixed);
    }
    let last = standing.at.max(input.last_step_at.unwrap_or(standing.at));
    if input.now.saturating_sub(last) > standing.lifetime_ms {
        return Some(ColdReason::Expired);
    }
    if input.held != Some(standing.hash.as_str()) && input.live != standing.hash {
        return Some(ColdReason::Unmatched);
    }
    None
}
