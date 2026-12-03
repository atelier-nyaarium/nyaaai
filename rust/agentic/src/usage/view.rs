//! Usage by feature and model, as a screen lists it.

use std::cmp::Ordering;
use std::collections::HashMap;

use nyaaai_contract::order::compare_text;
use nyaaai_contract::shapes::usage::{
    GenerationStats, UsageAsk, UsageModelRow, UsageRecord, UsageRequestRow, UsageView,
    UsageViewFeaturesItem, UsageViewOpen,
};

use crate::usage::meter::{Feature, KNOWN_FEATURES};

/// Requests listed for the open row.
const REQUESTS_SHOWN: usize = 100;

/// A stored model key, named.
#[derive(Debug, Clone, PartialEq)]
pub struct UsageName {
    /// One key per model.
    pub key: String,
    pub label: Option<String>,
    /// The model id a person reads.
    pub display: String,
}

/// One row's records, newest first.
struct Held<'a> {
    name: UsageName,
    entry: Option<String>,
    records: Vec<&'a UsageRecord>,
}

fn failed(record: &UsageRecord) -> bool {
    record.failure.is_some()
}

fn answered(record: &UsageRecord) -> bool {
    !failed(record) && record.cancelled != Some(true)
}

fn tokens_in(record: &UsageRecord) -> Option<f64> {
    stats(record).and_then(|stats| stats.in_).or(record.in_)
}

fn tokens_out(record: &UsageRecord) -> Option<f64> {
    stats(record).and_then(|stats| stats.out).or(record.out)
}

fn stats(record: &UsageRecord) -> Option<&GenerationStats> {
    record.stats.as_ref()
}

/// A JSON answer arrives whole, so its first token is the whole request.
fn first_token_of(record: &UsageRecord) -> f64 {
    record.first.unwrap_or(record.ms)
}

/// Output tokens per second.
fn speed_of(record: &UsageRecord) -> Option<f64> {
    let out = tokens_out(record)?;
    if out == 0.0 {
        return None;
    }
    let ms = match stats(record).and_then(|stats| stats.generation_ms) {
        Some(held) => held,
        None => record.first.map_or(record.ms, |first| record.ms - first),
    };
    (ms > 0.0).then(|| out / (ms / 1000.0))
}

/// Our first token past the provider's own.
fn routing_of(record: &UsageRecord) -> Option<f64> {
    let stats = stats(record)?;
    let theirs = match record.first {
        Some(_) => stats.latency_ms,
        None => stats.generation_ms.or(stats.latency_ms),
    };
    theirs.map(|held| {
        let gap = first_token_of(record) - held;
        if gap > 0.0 { gap } else { 0.0 }
    })
}

fn row_id(model: &str, entry: Option<&str>) -> String {
    format!("{}\n{}", model, entry.unwrap_or(""))
}

/// The most common failure; a tie takes the first by code unit.
fn reason_of(records: &[&UsageRecord]) -> Option<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for record in records {
        let Some(failure) = &record.failure else {
            continue;
        };
        match counts.iter_mut().find(|(code, _)| code == failure) {
            Some((_, count)) => *count += 1,
            None => counts.push((failure.clone(), 1)),
        }
    }
    counts.sort_by(|(left_code, left_count), (right_code, right_count)| {
        right_count
            .cmp(left_count)
            .then_with(|| compare_text(left_code, right_code))
    });
    counts.into_iter().next().map(|(code, _)| code)
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|left, right| left.partial_cmp(right).unwrap_or(Ordering::Equal));
    let middle = sorted.len() / 2;
    if sorted.len() % 2 == 1 {
        Some(sorted[middle])
    } else {
        Some((sorted[middle - 1] + sorted[middle]) / 2.0)
    }
}

fn row_of(held: &Held<'_>) -> UsageModelRow {
    let mut failures: u64 = 0;
    let mut judged: u64 = 0;
    let mut priced = false;
    let mut usd = 0.0;
    let mut estimated = false;
    let mut tokens_in_sum = 0.0;
    let mut tokens_out_sum = 0.0;
    let mut firsts: Vec<f64> = Vec::new();
    let mut speeds: Vec<f64> = Vec::new();
    for record in &held.records {
        if failed(record) {
            failures += 1;
        }
        if failed(record) || record.cancelled != Some(true) {
            judged += 1;
        }
        // Stats' cost prices a call recorded as unpriced.
        if record.unpriced != Some(()) || stats(record).and_then(|stats| stats.cost).is_some() {
            priced = true;
            usd += stats(record)
                .and_then(|stats| stats.cost)
                .unwrap_or(record.cost);
        }
        if record.estimated == Some(true) && stats(record).and_then(|stats| stats.cost).is_none() {
            estimated = true;
        }
        tokens_in_sum += tokens_in(record).unwrap_or(0.0);
        tokens_out_sum += tokens_out(record).unwrap_or(0.0);
        if answered(record) {
            firsts.push(first_token_of(record));
            if let Some(speed) = speed_of(record) {
                speeds.push(speed);
            }
        }
    }
    let via = held.entry.as_ref().map(|entry| {
        held.records
            .iter()
            .find_map(|record| record.label.clone())
            .unwrap_or_else(|| entry.clone())
    });
    UsageModelRow {
        model: held.name.key.clone(),
        label: held
            .name
            .label
            .clone()
            .unwrap_or_else(|| held.name.display.clone()),
        display: held.name.display.clone(),
        entry: held.entry.clone(),
        via,
        calls: held.records.len() as u64,
        usd: priced.then_some(usd),
        estimated,
        in_: tokens_in_sum,
        out: tokens_out_sum,
        first_token_ms: median(&firsts),
        tokens_per_second: median(&speeds),
        failed: failures,
        rate: if judged == 0 {
            0.0
        } else {
            failures as f64 / judged as f64
        },
        reason: reason_of(&held.records),
    }
}

fn request_of(record: &UsageRecord) -> UsageRequestRow {
    let finish = match &record.failure {
        Some(failure) => failure.clone(),
        None if record.cancelled == Some(true) => "cancelled".to_owned(),
        None => stats(record)
            .and_then(|stats| stats.finish.clone())
            .or_else(|| record.finish.clone())
            .unwrap_or_default(),
    };
    UsageRequestRow {
        id: record.id.clone(),
        at: record.at,
        lane: record.lane.clone(),
        provider: stats(record)
            .and_then(|stats| stats.provider.clone())
            .or_else(|| record.provider.clone()),
        in_: tokens_in(record),
        out: tokens_out(record),
        first_token_ms: answered(record).then(|| first_token_of(record)),
        routing_ms: routing_of(record),
        finish,
        failed: failed(record),
        app: record.app.clone(),
    }
}

/// The known features in order, then each other one in first-seen order.
fn features_of(records: &[UsageRecord]) -> Vec<UsageViewFeaturesItem> {
    let mut counts: Vec<(Feature, u64)> = KNOWN_FEATURES
        .iter()
        .map(|feature| ((*feature).to_owned(), 0))
        .collect();
    for record in records {
        match counts
            .iter_mut()
            .find(|(feature, _)| feature.as_str() == record.feature.as_str())
        {
            Some((_, count)) => *count += 1,
            None => counts.push((record.feature.clone(), 1)),
        }
    }
    counts
        .into_iter()
        .map(|(feature, calls)| UsageViewFeaturesItem { feature, calls })
        .collect()
}

/// `records` newest first; `name` names a stored model key as the host's other lists do.
pub fn usage_view(
    records: &[UsageRecord],
    ask: &UsageAsk,
    name: &dyn Fn(&str) -> UsageName,
) -> UsageView {
    let mut held: Vec<Held<'_>> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for record in records {
        if record.feature != ask.feature {
            continue;
        }
        let named = name(&record.model);
        let id = row_id(&named.key, record.entry.as_deref());
        match index.get(&id) {
            Some(at) => held[*at].records.push(record),
            None => {
                index.insert(id, held.len());
                held.push(Held {
                    name: named,
                    entry: record.entry.clone(),
                    records: vec![record],
                });
            }
        }
    }
    let open = ask.model.as_ref().and_then(|model| {
        let id = row_id(&name(model).key, ask.entry.as_deref());
        index.get(&id).map(|at| &held[*at])
    });
    let listed: Vec<&UsageRecord> = open.map_or_else(Vec::new, |held| {
        held.records
            .iter()
            .copied()
            .filter(|record| !ask.failures || failed(record))
            .collect()
    });
    let mut rows: Vec<UsageModelRow> = held.iter().map(row_of).collect();
    rows.sort_by(|left, right| {
        right
            .calls
            .cmp(&left.calls)
            .then_with(|| compare_text(&left.label, &right.label))
            .then_with(|| {
                compare_text(
                    left.via.as_deref().unwrap_or(""),
                    right.via.as_deref().unwrap_or(""),
                )
            })
    });
    UsageView {
        features: features_of(records),
        feature: ask.feature.clone(),
        rows,
        open: open.map(|held| UsageViewOpen {
            model: held.name.key.clone(),
            entry: held.entry.clone(),
            failures: ask.failures,
            requests: listed
                .iter()
                .take(REQUESTS_SHOWN)
                .map(|record| request_of(record))
                .collect(),
            more: listed.len().saturating_sub(REQUESTS_SHOWN) as u64,
        }),
    }
}
