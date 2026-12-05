use nyaaai_agentic::conversation::budget::{
    Budget, SizedView, TokenEstimator, budget_of, floating_tokens_of, tightest, window_of,
};
use nyaaai_agentic::conversation::results::{cut_text, shared_rooms};
use nyaaai_agentic::conversation::rotation::{
    cap_summary_to_budget, chunks_of, merge_coverage, plan_rotation, same_coverage,
};
use nyaaai_agentic::thread::entries::NO_COVER;
use nyaaai_contract::text::text_length;
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

fn sized(view: &RotationWindowInputViewsItem) -> SizedView {
    SizedView {
        prompt_limit: view.prompt_limit,
        tiers: match &view.price {
            Some(RotationWindowInputViewsItemPrice::Price(price)) => Some(price.tiers.clone()),
            _ => None,
        },
    }
}

/// Each view's window and budget; null is no view.
pub fn window(input: RotationWindowInput) -> Outcome<RotationWindowResult> {
    let views: Vec<Option<SizedView>> = input
        .views
        .iter()
        .map(|view| view.as_ref().map(sized))
        .collect();
    let windows = views
        .iter()
        .map(|view| {
            let held = window_of(view.as_ref());
            let budget = budget_of(view.as_ref());
            RotationWindowResultWindowsItem {
                prompt_tokens: held.prompt_tokens,
                output_tokens: held.output_tokens,
                floating_tokens: floating_tokens_of(&budget),
                budget: RotationWindowResultWindowsItemBudget {
                    pool_tokens: budget.pool_tokens,
                    keep_tokens: budget.keep_tokens,
                    summary_tokens: budget.summary_tokens,
                    restore_tokens: budget.restore_tokens,
                },
            }
        })
        .collect();
    let sized: Vec<&SizedView> = views.iter().flatten().collect();
    let tightest = if sized.len() < views.len() {
        None
    } else {
        tightest(&sized).map(|at| at as u64)
    };
    Ok(RotationWindowResult { windows, tightest })
}

/// A plan over the runs, and the coverage it merges into.
pub fn plan(input: RotationPlanInput) -> Outcome<RotationPlanResult> {
    let mut estimator = TokenEstimator::new();
    if let Some(chars) = input.chars_per_token {
        estimator.observe(chars, 1.0);
    }
    let budget = Budget {
        pool_tokens: input.budget.pool_tokens,
        keep_tokens: input.budget.keep_tokens,
        summary_tokens: input.budget.summary_tokens,
        restore_tokens: input.budget.restore_tokens,
    };
    let plan = plan_rotation(
        &input.runs,
        &budget,
        &estimator,
        &input.current,
        input.locked.as_deref().unwrap_or_default(),
        input.carried.unwrap_or(0.0),
    );
    let covers = input.covers.unwrap_or(NO_COVER);
    let coverage = merge_coverage(&covers, (&plan).into(), &input.runs, &input.current);
    let same = same_coverage(&covers, &coverage);
    Ok(RotationPlanResult {
        rotation: RotationPlanResultRotation {
            summarize: plan.summarize,
            keep: plan.keep,
            elide: plan.elide,
            runs: plan.runs,
            steps: plan.steps,
            messages: plan.messages,
        },
        coverage,
        same,
    })
}

pub fn summary_cap(input: RotationSummaryCapInput) -> Outcome<RotationSummaryCapResult> {
    let capped = cap_summary_to_budget(&input.summary, input.max_size as usize);
    let length = text_length(&capped) as u64;
    Ok(RotationSummaryCapResult { capped, length })
}

pub fn chunks(input: RotationChunksInput) -> Outcome<RotationChunksResult> {
    Ok(RotationChunksResult {
        chunks: chunks_of(&input.text, input.max_chars),
    })
}

pub fn cut(input: RotationCutInput) -> Outcome<RotationCutResult> {
    let cuts = input
        .rows
        .iter()
        .map(|row| {
            let made = cut_text(&row.text, row.room as usize);
            RotationCutResultCutsItem {
                text: made.text.into_owned(),
                shown: made.shown as u64,
            }
        })
        .collect();
    Ok(RotationCutResult { cuts })
}

pub fn rooms(input: RotationRoomsInput) -> Outcome<RotationRoomsResult> {
    let lengths: Vec<usize> = input.lengths.iter().map(|each| *each as usize).collect();
    let rooms = shared_rooms(&lengths, input.left as usize)
        .into_iter()
        .map(|each| each as u64)
        .collect();
    Ok(RotationRoomsResult { rooms })
}
