//! Model tester case harness.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nyaaai_agentic::model_test::context::models_notice;
use nyaaai_agentic::model_test::runner::locked;
use nyaaai_agentic::model_test::test_model::test_model;
use nyaaai_agentic::model_test::tools::tester_tools;
use nyaaai_agentic::model_test::types::{
    ModelTestDeps, ModelTestResult, ModelTestRun, TestError, TestState,
};
use nyaaai_agentic::provider::incarnation::EntryRegistry;
use nyaaai_agentic::provider::kind::{KINDS, KindDeps, KindError, Listed, Tester};
use nyaaai_agentic::transport::static_key;
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::fetch::{Fetch, FetchError, FetchRequest, FetchResponse};
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::CountedIds;
use nyaaai_contract::shapes::model::{ModelRow, ModelUse, ModelView, ModelViewPrice};
use nyaaai_contract::shapes::provider::EntryFields;
use nyaaai_contract::time::Clock;
use nyaaai_testkit::cases::{Outcome, block_on, runtime};
use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
use nyaaai_testkit::scripted_fetch::ScriptedFetch;
use nyaaai_testkit::scripted_ports::{ScriptedEntryKeys, ScriptedProviderList};

use super::conversation::exchange_of;
use super::shapes::*;

////////////////////////////////
//  Interfaces & Types

/// Cancels selected network request.
struct Counted {
    played: Arc<ScriptedFetch>,
    requests: AtomicU64,
    cancel_at: Option<u64>,
    cancel: CancelToken,
}

/// Scripted tester view.
struct Stub {
    listed: Option<TesterRunInputListed>,
    view: TesterView,
}

////////////////////////////////
//  Constants

const KEY: &str = "fake-tester-key";

////////////////////////////////
//  Functions & Helpers

impl Fetch for Counted {
    fn fetch(
        &self,
        request: FetchRequest,
        cancel: CancelToken,
    ) -> BoxFuture<'_, Result<FetchResponse, FetchError>> {
        let at = self.requests.fetch_add(1, Ordering::SeqCst) + 1;
        if self.cancel_at == Some(at) {
            self.cancel.cancel();
        }
        self.played.fetch(request, cancel)
    }
}

impl Tester for Stub {
    fn listed<'a>(
        &'a self,
        _id: &'a str,
        _cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Option<Listed>, KindError>> {
        let listed = self.listed.as_ref().map(|held| Listed {
            label: held.label.clone(),
            reasoning: held.reasoning,
        });
        Box::pin(async move { Ok(listed) })
    }

    fn view<'a>(
        &'a self,
        row: &'a ModelRow,
        use_: ModelUse,
        _cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<ModelView, KindError>> {
        let view = &self.view;
        let status = match view.analysis {
            Some(analysis) if use_.name == "analysis" => analysis,
            _ => view.status,
        };
        let held = ModelView {
            row: row.clone(),
            status,
            retired_on: None,
            efforts: view.efforts.clone(),
            prompt_limit: None,
            output_limit: None,
            price: view.price.as_ref().map(|price| match price {
                TesterViewPrice::Price(held) => ModelViewPrice::Price(held.clone()),
                TesterViewPrice::Free => ModelViewPrice::Free,
                TesterViewPrice::Unknown => ModelViewPrice::Unknown,
            }),
            cache_write1h: None,
            hosts: view.hosts.clone(),
            data_kept: None,
            api: None,
            cache: None,
        };
        Box::pin(async move { Ok(held) })
    }
}

fn state_of(state: &TestState) -> TesterState {
    let checks = &state.checks;
    TesterState {
        checks: TesterStateChecks {
            tool_plus: checks.tool_plus.clone(),
            recovery: checks.recovery.clone(),
            reasoning: checks.reasoning.clone(),
            schema: checks.schema.clone(),
            cache: checks.cache.clone(),
        },
        current: state.current,
        spent: state.spent,
        estimated: state.estimated,
    }
}

fn result_of(ran: Result<ModelTestResult, TestError>) -> TesterResult {
    match ran {
        Ok(ModelTestResult::Completed(record)) => {
            TesterResult::Completed(TesterResultCompleted { record })
        }
        Ok(ModelTestResult::Cancelled) => TesterResult::Cancelled(TesterResultCancelled {}),
        Ok(ModelTestResult::Unavailable(status)) => {
            TesterResult::Unavailable(TesterResultUnavailable { status })
        }
        Err(error) => TesterResult::Error(TesterResultError {
            message: error.to_string(),
        }),
    }
}

////////////////////////////////
//  Cases

pub fn notices(input: TesterNoticesInput) -> Outcome<TesterNoticesResult> {
    let models = input.notices.iter().map(models_notice).collect();
    Ok(TesterNoticesResult { models })
}

pub fn run(input: TesterRunInput) -> Outcome<TesterRunResult> {
    block_on(tested(input))?
}

async fn tested(input: TesterRunInput) -> Outcome<TesterRunResult> {
    let scheduler = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(
        input.start_ms,
    ))));
    let played = Arc::new(ScriptedFetch::new(
        input.exchanges.iter().map(exchange_of).collect(),
        Arc::clone(&scheduler),
    ));
    let cancel = CancelToken::new();
    let fetch = Arc::new(Counted {
        played,
        requests: AtomicU64::new(0),
        cancel_at: input.cancel_at,
        cancel: cancel.clone(),
    });
    let deps = KindDeps {
        runtime: runtime(),
        fetch: Arc::clone(&fetch) as Arc<dyn Fetch>,
        scheduler: Arc::clone(&scheduler) as _,
        log: Arc::new(|_| {}),
        user_agent: "cases/1.0".to_owned(),
        base_url: None,
        budgets: None,
    };
    let entries = EntryRegistry::new(
        Arc::new(ScriptedProviderList::new(vec![input.entry.clone()])),
        &ScriptedEntryKeys::new(),
    );
    let incarnation = entries
        .incarnation(&input.entry.id)
        .ok_or_else(|| "The entry is listed.".to_owned())?;
    let kind = KINDS
        .iter()
        .find(|held| held.kind() == input.entry.kind)
        .cloned()
        .ok_or_else(|| "The entry's kind is known.".to_owned())?;
    let entry = &input.entry;
    let fields = EntryFields {
        kind: entry.kind,
        label: entry.label.clone(),
        plan: entry.plan,
        url: entry.url.clone(),
        extra_usage: entry.extra_usage,
    };
    let transport = kind.transport(&fields, Arc::new(static_key(KEY)), &deps)?;
    let states = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::new(Mutex::new(Vec::new()));
    let (seen, told) = (Arc::clone(&states), Arc::clone(&log));
    let clock = Arc::clone(&scheduler);
    let ran = test_model(
        &input.id,
        ModelTestRun {
            cancel,
            progress: Some(Arc::new(move |state: &TestState| {
                locked(&seen).push(state_of(state));
            })),
            only: input.only.clone(),
            runs: input.runs,
        },
        ModelTestDeps {
            incarnation,
            kind,
            deps,
            transport,
            tester: Arc::new(Stub {
                listed: input.listed.clone(),
                view: input.view.clone(),
            }),
            tools: tester_tools(),
            now: Arc::new(move || clock.now_ms()),
            ids: Arc::new(CountedIds::new("t-")),
            log: Some(Arc::new(move |line: &str| {
                locked(&told).push(line.to_owned());
            })),
            scheduler,
            turn_ms: None,
            schema_ms: None,
            meter: None,
        },
    )
    .await;
    entries.dispose();
    let states = std::mem::take(&mut *locked(&states));
    let log = std::mem::take(&mut *locked(&log));
    Ok(TesterRunResult {
        result: result_of(ran),
        states,
        log,
        requests: fetch.requests.load(Ordering::SeqCst) as i64,
    })
}
