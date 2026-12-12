//! Runs every check.

use std::sync::{Arc, Mutex, MutexGuard};

use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::shapes::model::{CacheMode, CheckVerdict};
use nyaaai_contract::shapes::settings::{Check, CheckState, TestViewChecks};

use super::types::{TestError, TestState};

////////////////////////////////
//  Interfaces & Types

pub type AttemptFuture = BoxFuture<'static, Result<CheckVerdict, TestError>>;

pub type Attempt = Box<dyn Fn(CacheMode) -> AttemptFuture + Send + Sync>;

pub struct CheckPlan {
    pub modes: Vec<CacheMode>,
    /// Stops on first pass.
    pub first: bool,
    pub attempt: Attempt,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckResult {
    pub verdict: CheckVerdict,
    /// Mode of first pass.
    pub mode: Option<CacheMode>,
}

#[derive(Clone)]
pub struct RunnerContext {
    pub state: Arc<Mutex<TestState>>,
    pub report: Arc<dyn Fn() + Send + Sync>,
    pub cancel: CancelToken,
    pub runs: u64,
}

////////////////////////////////
//  Functions & Helpers

pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn fresh_state() -> TestState {
    let none = || CheckState {
        done: 0,
        passed: 0,
        verdict: None,
    };
    TestState {
        checks: TestViewChecks {
            tool_plus: none(),
            recovery: none(),
            reasoning: none(),
            schema: none(),
            cache: none(),
        },
        current: None,
        spent: 0.0,
        estimated: false,
    }
}

pub fn counts_of(checks: &mut TestViewChecks, check: Check) -> &mut CheckState {
    match check {
        Check::ToolPlus => &mut checks.tool_plus,
        Check::Recovery => &mut checks.recovery,
        Check::Reasoning => &mut checks.reasoning,
        Check::Schema => &mut checks.schema,
        Check::Cache => &mut checks.cache,
    }
}

/// Errors stay separate.
pub async fn run_check(
    ctx: &RunnerContext,
    check: Check,
    plan: CheckPlan,
) -> Result<CheckResult, TestError> {
    let settle = |verdict: CheckVerdict, mode: Option<CacheMode>| {
        counts_of(&mut locked(&ctx.state).checks, check).verdict = Some(verdict);
        (ctx.report)();
        CheckResult { verdict, mode }
    };
    locked(&ctx.state).current = Some(check);
    (ctx.report)();
    let mut applicable = 0;
    for mode in &plan.modes {
        for _ in 0..ctx.runs {
            let verdict = (plan.attempt)(*mode).await?;
            if ctx.cancel.is_cancelled() {
                return Err(TestError::Message("cancelled".to_owned()));
            }
            {
                let mut state = locked(&ctx.state);
                let counts = counts_of(&mut state.checks, check);
                counts.done += 1;
                if verdict == CheckVerdict::Pass {
                    counts.passed += 1;
                }
            }
            if verdict != CheckVerdict::NA {
                applicable += 1;
            }
            (ctx.report)();
            if plan.first && verdict == CheckVerdict::Pass {
                return Ok(settle(CheckVerdict::Pass, Some(*mode)));
            }
        }
    }
    // Missing mode yields NA.
    if plan.first {
        return Ok(settle(CheckVerdict::NA, None));
    }
    let passed = counts_of(&mut locked(&ctx.state).checks, check).passed;
    Ok(settle(
        if applicable == 0 {
            CheckVerdict::NA
        } else if passed == applicable {
            CheckVerdict::Pass
        } else {
            CheckVerdict::Fail
        },
        None,
    ))
}
