//! Model check plans.

use std::sync::Arc;

use nyaaai_contract::number::{fixed_text, number_text, round_half_up};
use nyaaai_contract::shapes::conversation::AnswerSpec;
use nyaaai_contract::shapes::model::{CacheMode, CheckVerdict, ModelStatus, ModelViewPrice};
use nyaaai_contract::shapes::settings::Check;
use nyaaai_contract::shapes::step::{Effort, NormalizedUsage};

use super::context::{Asked, Ended, ModelTestContext, TalkOptions, reasoned, text_of};
use super::prompts::{CACHE_QUESTIONS, OCEAN, RECOVERED, cache_opening, oceanic};
use super::runner::{AttemptFuture, CheckPlan, locked};
use super::types::TestError;
use crate::models::uses::ANALYSIS;
use crate::prompts::{
    TESTER_EXAMPLE_RESPONSE, TESTER_RECOVERY, tester_cache_question, tester_tool_chain,
    tester_turn_state,
};
use crate::provider::kind::KindError;
use crate::thread::entries::step_calls;
use crate::usage::cost::step_cost;

////////////////////////////////
//  Constants

const SCHEMA_MS: i64 = 120_000;

////////////////////////////////
//  Functions & Helpers

type Ctx = Arc<ModelTestContext>;

/// A kind's refusal ends the run.
pub fn kind_error(error: KindError) -> TestError {
    TestError::Message(match error {
        KindError::Cancelled => "cancelled".to_owned(),
        KindError::TimedOut => "timed out".to_owned(),
        KindError::Provider(held) => held.to_string(),
        KindError::Message(message) => message,
    })
}

/// One mode, `runs` attempts.
fn plan(ctx: &Ctx, attempt: fn(Ctx, CacheMode) -> AttemptFuture) -> CheckPlan {
    let held = Arc::clone(ctx);
    CheckPlan {
        modes: vec![ctx.row.cache],
        first: false,
        attempt: Box::new(move |mode| attempt(Arc::clone(&held), mode)),
    }
}

fn tool_plus(ctx: Ctx, _mode: CacheMode) -> AttemptFuture {
    Box::pin(async move {
        let (tools, calls) = ctx.harness_tools()?;
        let ran = ctx
            .talk(TalkOptions {
                tools: Some(tools),
                ..TalkOptions::default()
            })
            .send(tester_tool_chain(&ctx.d.tools.ratio_tool), Asked::default())
            .await?;
        let calls = locked(&calls).clone();
        let ok = ran.outcome == Ended::Done
            && calls.iter().filter(|call| call.ok).count() >= 3
            && !text_of(ran.steps.last()).is_empty();
        Ok(if ok {
            CheckVerdict::Pass
        } else {
            ctx.failed("Tool+", &ran, &calls)
        })
    })
}

fn recovery(ctx: Ctx, _mode: CacheMode) -> AttemptFuture {
    Box::pin(async move {
        let (tools, calls) = ctx.harness_tools()?;
        let ran = ctx
            .talk(TalkOptions {
                tools: Some(tools),
                ..TalkOptions::default()
            })
            .send(TESTER_RECOVERY.to_owned(), Asked::default())
            .await?;
        let calls = locked(&calls).clone();
        let reads: Vec<_> = calls
            .iter()
            .filter(|call| call.name == ctx.d.tools.note_tool)
            .collect();
        let refused_at = reads.iter().position(|call| !call.ok);
        let ok = ran.outcome == Ended::Done
            && refused_at.is_some_and(|at| reads[at + 1..].iter().any(|call| call.ok))
            && RECOVERED.test(&text_of(ran.steps.last()));
        Ok(if ok {
            CheckVerdict::Pass
        } else {
            ctx.failed("Bad-argument recovery", &ran, &calls)
        })
    })
}

// Unpinned: the finished turn proves the replay.
fn reasoning(ctx: Ctx, _mode: CacheMode) -> AttemptFuture {
    Box::pin(async move {
        if !ctx.reasons {
            return Ok(CheckVerdict::NA);
        }
        if let Some(pins) = &ctx.pins {
            pins.pin(&ctx.hop);
        }
        let verdict = reasoned_turn(&ctx).await;
        if let Some(pins) = &ctx.pins {
            pins.pin(&[]);
        }
        verdict
    })
}

async fn reasoned_turn(ctx: &Ctx) -> Result<CheckVerdict, TestError> {
    let (tools, calls) = ctx.harness_tools()?;
    let ran = ctx
        .talk(TalkOptions {
            tools: Some(tools),
            effort: Some(Effort::High),
            ..TalkOptions::default()
        })
        .send(tester_tool_chain(&ctx.d.tools.ratio_tool), Asked::default())
        .await?;
    let calls = locked(&calls).clone();
    if ran.outcome != Ended::Done {
        return Ok(ctx.failed("Reasoning passed back", &ran, &calls));
    }
    if !ran
        .steps
        .iter()
        .any(|step| !step_calls(step).is_empty() && reasoned(step))
    {
        return Ok(CheckVerdict::NA);
    }
    let earlier = ran.steps.split_last().map_or(&[][..], |(_, rest)| rest);
    let carried =
        earlier.iter().any(reasoned) && ctx.pins.as_ref().is_none_or(|pins| pins.passed_back());
    Ok(if carried {
        CheckVerdict::Pass
    } else {
        ctx.failed("Reasoning passed back", &ran, &calls)
    })
}

fn schema(ctx: Ctx, _mode: CacheMode) -> AttemptFuture {
    Box::pin(async move {
        // Strict schema needs ZDR.
        let view = ctx
            .d
            .tester
            .view(&ctx.row, ANALYSIS.clone(), &ctx.runner.cancel)
            .await
            .map_err(kind_error)?;
        if view.status != ModelStatus::Ok {
            return Ok(CheckVerdict::Fail);
        }
        // One step: the first answer counts.
        let ran = ctx
            .talk(TalkOptions {
                use_: Some(ANALYSIS.clone()),
                step_cap: Some(1),
                ..TalkOptions::default()
            })
            .send(
                TESTER_EXAMPLE_RESPONSE.to_owned(),
                Asked {
                    state: None,
                    answer: Some(AnswerSpec {
                        name: "Response".to_owned(),
                        schema: OCEAN.clone(),
                    }),
                    deadline_ms: Some(ctx.d.schema_ms.unwrap_or(SCHEMA_MS)),
                },
            )
            .await?;
        Ok(if oceanic(ran.answer.as_ref()) {
            CheckVerdict::Pass
        } else {
            CheckVerdict::Fail
        })
    })
}

// Check reported cache growth.
fn cache(ctx: Ctx, mode: CacheMode) -> AttemptFuture {
    Box::pin(async move {
        // Nothing to compare unpriced.
        if matches!(
            ctx.view.price,
            Some(ModelViewPrice::Free | ModelViewPrice::Unknown)
        ) {
            return Ok(CheckVerdict::NA);
        }
        let held = ctx.talk(TalkOptions {
            cache: Some(mode),
            ..TalkOptions::default()
        });
        let mut prompts = vec![cache_opening(&ctx.d.ids.new_id())];
        prompts.extend(
            CACHE_QUESTIONS
                .iter()
                .map(|name| tester_cache_question(name)),
        );
        let count = number_text(prompts.len() as f64);
        let mut follow_ups: Vec<f64> = Vec::new();
        let (mut paid, mut full, mut priced, mut estimated) = (0.0, 0.0, true, false);
        for (at, prompt) in prompts.into_iter().enumerate() {
            let state = tester_turn_state(&number_text((at + 1) as f64), &count);
            let ran = held
                .send(
                    prompt,
                    Asked {
                        state: Some(state),
                        ..Asked::default()
                    },
                )
                .await?;
            let cached: f64 = ran
                .steps
                .iter()
                .map(|step| {
                    step.tokens
                        .as_ref()
                        .and_then(|tokens| tokens.cached)
                        .unwrap_or(0.0)
                })
                .sum();
            let sent: f64 = ran
                .steps
                .iter()
                .map(|step| step.tokens.as_ref().map_or(0.0, |tokens| tokens.input))
                .sum();
            let mut hosts: Vec<&str> = Vec::new();
            for host in ran
                .steps
                .iter()
                .filter_map(|step| step.producer.host.as_deref())
            {
                if !hosts.contains(&host) {
                    hosts.push(host);
                }
            }
            let shown = if hosts.is_empty() {
                String::new()
            } else {
                format!(" ({})", hosts.join(", "))
            };
            ctx.log(&format!(
                "Cache {}, turn {}{shown}: {} of {} prompt tokens cached",
                mode.as_str(),
                at + 1,
                number_text(cached),
                number_text(sent)
            ));
            for step in &ran.steps {
                // Check uncached host billing.
                let usage = step.tokens.as_ref().map(|tokens| NormalizedUsage {
                    input: tokens.input,
                    output: tokens.output,
                    cached: None,
                    cache_write: None,
                    reasoning: None,
                    cost: None,
                    upstream_cost: None,
                    byok: None,
                    billing_source: None,
                    list_cost: None,
                    allowance: None,
                });
                let uncached = step_cost(usage.as_ref(), ctx.view.price.as_ref(), false);
                paid += step.cost.as_ref().map_or(0.0, |cost| cost.usd);
                estimated |= step.cost.as_ref().is_some_and(|cost| cost.estimated);
                full += uncached.usd;
                priced &= uncached.usd > 0.0;
            }
            if ran.outcome != Ended::Done {
                return Ok(ctx.failed("Cache", &ran, &[]));
            }
            if at > 0 {
                follow_ups.push(cached);
            }
        }
        if priced {
            ctx.log(&format!(
                "Cache {}: paid {}${} of about ${} uncached, {}% saved",
                mode.as_str(),
                if estimated { "about " } else { "" },
                fixed_text(paid, 4),
                fixed_text(full, 4),
                number_text(round_half_up((1.0 - paid / full) * 100.0))
            ));
        }
        let grew = follow_ups.iter().enumerate().any(|(at, cached)| {
            follow_ups[..at]
                .iter()
                .any(|earlier| *earlier > 0.0 && cached > earlier)
        });
        Ok(if grew {
            CheckVerdict::Pass
        } else {
            CheckVerdict::Fail
        })
    })
}

/// Each check's plan over the run's context.
pub fn check_plan(check: Check, ctx: &Ctx) -> CheckPlan {
    match check {
        Check::ToolPlus => plan(ctx, tool_plus),
        Check::Recovery => plan(ctx, recovery),
        Check::Reasoning => plan(ctx, reasoning),
        Check::Schema => plan(ctx, schema),
        Check::Cache => {
            let held = Arc::clone(ctx);
            CheckPlan {
                modes: vec![CacheMode::Implicit, CacheMode::Explicit],
                first: true,
                attempt: Box::new(move |mode| cache(Arc::clone(&held), mode)),
            }
        }
    }
}
