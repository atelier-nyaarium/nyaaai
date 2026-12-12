//! Runs synthetic model checks.

use std::sync::{Arc, Mutex};

use nyaaai_contract::json::Record;
use nyaaai_contract::number::round_half_up;
use nyaaai_contract::shapes::model::{
    Binding, CacheFound, CacheMode, CheckVerdict, ModelRow, ModelRowVerifiedPrice, ModelStatus,
    ModelViewPrice, RowIdentity, TestChecks, TestRecord, TestRecordVerifiedPrice,
};
use nyaaai_contract::shapes::step::Effort;
use nyaaai_contract::time::day_key;

use super::checks::{check_plan, kind_error};
use super::context::ModelTestContext;
use super::runner::{CheckResult, fresh_state, locked, run_check};
use super::types::{ModelTestDeps, ModelTestResult, ModelTestRun, TestError};
use crate::models::curated::MODELS;
use crate::models::row_key::{parse_row_key_text, served_id_of, shown_id};
use crate::models::uses::CHAT;
use crate::settings::browser::CHECKS;

////////////////////////////////
//  Functions & Helpers

/// Only a completed run carries a record.
pub async fn test_model(
    id: &str,
    run: ModelTestRun,
    d: ModelTestDeps,
) -> Result<ModelTestResult, TestError> {
    let cancel = run.cancel.clone();
    match tested(id, run, d).await {
        Err(_) if cancel.is_cancelled() => Ok(ModelTestResult::Cancelled),
        held => held,
    }
}

async fn tested(
    id: &str,
    run: ModelTestRun,
    d: ModelTestDeps,
) -> Result<ModelTestResult, TestError> {
    let cancel = run.cancel.clone();
    let state = Arc::new(Mutex::new(fresh_state()));
    let kind = d.incarnation.entry().kind;
    let identity = parse_row_key_text(id)
        .filter(|identity| !matches!(identity, RowIdentity::Curated(_)))
        .ok_or_else(|| TestError::Message(format!("{id} is not a tested row.")))?;
    let served = served_id_of(&identity).unwrap_or_default().to_owned();
    let listed = d
        .tester
        .listed(&served, &cancel)
        .await
        .map_err(kind_error)?;
    let row = MODELS
        .iter()
        .find(|candidate| {
            candidate
                .bindings
                .get(kind.as_str())
                .is_some_and(|binding| binding.id == served)
        })
        .cloned()
        .unwrap_or_else(|| {
            let mut bindings = Record::new();
            bindings.insert(kind.as_str(), Binding { id: served.clone() });
            ModelRow {
                key: id.to_owned(),
                bindings,
                family: id.to_owned(),
                label: listed
                    .as_ref()
                    .map_or_else(|| shown_id(&identity), |held| held.label.clone()),
                reasoning: listed.as_ref().is_some_and(|held| held.reasoning),
                schema: false,
                cache: CacheMode::Implicit,
                verified: String::new(),
                verified_price: ModelRowVerifiedPrice {
                    prompt: 0.0,
                    completion: 0.0,
                },
                identity: identity.clone(),
            }
        });
    let view = d
        .tester
        .view(&row, CHAT.clone(), &cancel)
        .await
        .map_err(kind_error)?;
    if view.status != ModelStatus::Ok {
        return Ok(ModelTestResult::Unavailable(view.status));
    }

    // Unbilled on failure; any level, high resolves down.
    let reasons = view.efforts.iter().any(|effort| *effort != Effort::None);
    let pins: Option<Arc<dyn crate::provider::kind::Pins>> = d.tester.pins().map(Arc::from);
    let hop = match (&pins, reasons) {
        (Some(pins), true) => {
            let hop = pins
                .hop(&served, &view, &cancel)
                .await
                .map_err(kind_error)?;
            if let Some(log) = &d.log {
                log(&format!(
                    "Hop: {}",
                    if hop.is_empty() {
                        "none, fewer than two zero-retention providers".to_owned()
                    } else {
                        hop.join(", ")
                    }
                ));
            }
            hop
        }
        _ => Vec::new(),
    };

    let efforts = !view.efforts.is_empty();
    let priced = match &view.price {
        Some(ModelViewPrice::Price(price)) => Some(price.clone()),
        _ => None,
    };
    let ctx = ModelTestContext::new(
        id.to_owned(),
        row.clone(),
        view,
        reasons,
        hop,
        pins,
        &run,
        d,
        Arc::clone(&state),
    );
    let mut results: Vec<CheckResult> = Vec::new();
    for check in CHECKS {
        let chosen = run.only.as_ref().is_none_or(|only| only.contains(&check));
        results.push(if chosen {
            run_check(&ctx.runner, check, check_plan(check, &ctx)).await?
        } else {
            CheckResult {
                verdict: CheckVerdict::NA,
                mode: None,
            }
        });
    }
    let verdict = |at: usize| {
        results
            .get(at)
            .map_or(CheckVerdict::NA, |held| held.verdict)
    };

    // Only a listed price counts.
    let date = day_key((ctx.d.now)(), 0)
        .ok_or_else(|| TestError::Message("The clock gave no date.".to_owned()))?;
    let held = locked(&state).clone();
    let record = TestRecord {
        label: row.label,
        date,
        cost: round_half_up(held.spent * 1e6) / 1e6,
        estimated: held.estimated.then_some(true),
        checks: TestChecks {
            tool_plus: verdict(0),
            recovery: verdict(1),
            reasoning: verdict(2),
            schema: verdict(3),
        },
        reasoning: efforts,
        cache: match results.get(4).and_then(|held| held.mode) {
            Some(CacheMode::Implicit) => CacheFound::Implicit,
            Some(CacheMode::Explicit) => CacheFound::Explicit,
            None => CacheFound::None,
        },
        verified_price: TestRecordVerifiedPrice {
            prompt: priced.as_ref().map_or(0.0, |price| price.prompt.1),
            completion: priced.as_ref().map_or(0.0, |price| price.completion.1),
        },
    };
    Ok(ModelTestResult::Completed(record))
}
