//! Reminder behavior cases.

use nyaaai_agentic::conversation::front::{self, ColdInput, StandingFront};
use nyaaai_contract::fingerprint::fingerprint;
use nyaaai_contract::reminder::{self, ModelMessageParts};
use nyaaai_contract::shapes::step::{CanonicalRequestCache, CanonicalRequestCacheKind};
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

pub fn lines(input: ReminderLinesInput) -> Outcome<ReminderLinesResult> {
    Ok(ReminderLinesResult {
        neutral: input
            .texts
            .iter()
            .map(|text| reminder::neutralize_markup(text))
            .collect(),
        collapsed: input
            .texts
            .iter()
            .map(|text| reminder::collapsed_line(text))
            .collect(),
    })
}

pub fn blocks(input: ReminderBlocksInput) -> Outcome<ReminderBlocksResult> {
    Ok(ReminderBlocksResult {
        each: input
            .reminders
            .iter()
            .map(|held| reminder::reminder_block(held).as_str().to_string())
            .collect(),
        joined: reminder::reminder_blocks(&input.reminders)
            .as_str()
            .to_string(),
    })
}

pub fn modes(input: ReminderModesInput) -> Outcome<ReminderModesResult> {
    Ok(ReminderModesResult {
        blocks: input
            .modes
            .iter()
            .map(|held| reminder::mode_block(held).as_str().to_string())
            .collect(),
    })
}

pub fn capped(input: ReminderCappedInput) -> Outcome<ReminderCappedResult> {
    Ok(ReminderCappedResult {
        blocks: input
            .caps
            .iter()
            .map(|cap| {
                let cap = usize::try_from(*cap).unwrap_or(usize::MAX);
                reminder::capped_reminder_blocks(&input.reminders, cap)
                    .as_str()
                    .to_string()
            })
            .collect(),
    })
}

pub fn compose(input: ReminderComposeInput) -> Outcome<ReminderComposeResult> {
    let reminders = reminder::reminder_blocks(&input.reminders);
    Ok(ReminderComposeResult {
        message: reminder::compose_model_message(ModelMessageParts {
            files: input.files.as_deref(),
            reminders: Some(&reminders),
            body: input.body.as_deref(),
        }),
    })
}

pub fn fingerprints(input: ReminderFingerprintsInput) -> Outcome<ReminderFingerprintsResult> {
    Ok(ReminderFingerprintsResult {
        hashes: input.parts.iter().map(|parts| fingerprint(parts)).collect(),
    })
}

pub fn cold(input: ReminderColdInput) -> Outcome<ReminderColdResult> {
    let reasons = input
        .rows
        .iter()
        .map(|row| {
            let standing = row.standing.as_ref().map(|held| StandingFront {
                hash: held.hash.clone(),
                fixed: held.fixed.clone(),
                lifetime_ms: held.lifetime_ms,
                at: held.at,
            });
            front::cold_reason(ColdInput {
                standing: standing.as_ref(),
                rewritten: row.rewritten,
                last_step_at: row.last_step_at,
                now: row.now,
                fixed: &row.fixed,
                held: row.held.as_deref(),
                live: &row.live,
                reload: row.reload,
            })
            .map(|reason| reason.as_str().to_string())
        })
        .collect();
    Ok(ReminderColdResult { reasons })
}

pub fn lifetimes(input: ReminderLifetimesInput) -> Outcome<ReminderLifetimesResult> {
    let ms = input
        .rows
        .iter()
        .map(|row| {
            let kind = match row.kind {
                ReminderLifetimesInputRowsItemKind::None => CanonicalRequestCacheKind::None,
                ReminderLifetimesInputRowsItemKind::Implicit => CanonicalRequestCacheKind::Implicit,
                ReminderLifetimesInputRowsItemKind::Explicit => CanonicalRequestCacheKind::Explicit,
            };
            let ask = CanonicalRequestCache {
                kind,
                ttl: row.long.then_some(()),
            };
            i64::try_from(front::cache_lifetime_ms(&ask, row.found_ms)).unwrap_or(i64::MAX)
        })
        .collect();
    Ok(ReminderLifetimesResult { ms })
}
