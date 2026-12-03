//! Model browser cases.

use std::sync::{Arc, Mutex};

use nyaaai_agentic::provider::incarnation::EntryRegistry;
use nyaaai_agentic::provider::kind::{Browser, KindError};
use nyaaai_agentic::settings::browser::{self, ModelAction, ModelSearch};
use nyaaai_agentic::settings::model_details::{DetailRead, ModelDetails};
use nyaaai_agentic::settings::models::{RecordView, TestVerdict};
use nyaaai_agentic::settings::provider_rows::{StateText, Tone};
use nyaaai_contract::cancel::CancelToken;
use nyaaai_contract::entry_keys::KeyAnswer;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::model::{BrowseDetail, BrowseModel, CacheFound, CheckVerdict};
use nyaaai_contract::shapes::provider::ProviderEntry;
use nyaaai_contract::shapes::settings::{
    TestVerdictFailed, TestVerdictFailedGate, TestVerdictPassed,
};
use nyaaai_testkit::cases::{Outcome, block_on, runtime};
use nyaaai_testkit::scripted_ports::{ScriptedEntryKeys, ScriptedProviderList};

use super::super::shapes::*;

/// One generated shape as another with the same wire form.
fn convert<From: Shape, To: Shape>(held: &From) -> Outcome<To> {
    To::decode(&held.encode()).map_err(|refused| refused.to_string())
}

fn gate_of(gate: BrowserRecordVerdictFailedGate) -> TestVerdictFailedGate {
    match gate {
        BrowserRecordVerdictFailedGate::ToolPlus => TestVerdictFailedGate::ToolPlus,
        BrowserRecordVerdictFailedGate::Recovery => TestVerdictFailedGate::Recovery,
        BrowserRecordVerdictFailedGate::Reasoning => TestVerdictFailedGate::Reasoning,
    }
}

fn record_of(record: &BrowserRecord) -> Outcome<RecordView> {
    Ok(RecordView {
        verdict: match &record.verdict {
            BrowserRecordVerdict::Passed(_) => TestVerdict::Passed(TestVerdictPassed {}),
            BrowserRecordVerdict::Failed(held) => TestVerdict::Failed(TestVerdictFailed {
                gate: gate_of(held.gate),
            }),
        },
        added: record.added,
        checks: record.checks.clone(),
        cache: convert::<_, CacheFound>(&record.cache)?,
        cost: record.cost,
        estimated: record.estimated,
        date: record.date.clone(),
    })
}

fn state_result(state: &StateText) -> BrowserState {
    BrowserState {
        tone: state.tone.map(|tone| match tone {
            Tone::Ok => BrowserStateTone::Ok,
            Tone::Warn => BrowserStateTone::Warn,
            Tone::Bad => BrowserStateTone::Bad,
        }),
        text: state.text.clone(),
    }
}

fn action_result(action: &ModelAction) -> BrowserAction {
    BrowserAction {
        state: action.state.as_ref().map(state_result),
        spent: action.spent.clone(),
        add: action.add,
        test: action.test.as_ref().map(|offer| BrowserActionTest {
            text: offer.text.clone(),
            free: offer.free,
            ready: offer.ready,
            note: offer.note.as_ref().map(state_result),
        }),
    }
}

fn lines_result(record: &RecordView) -> Outcome<Vec<BrowseModelCardResultLinesItem>> {
    browser::record_lines(&record.checks, record.cache)
        .into_iter()
        .map(|line| {
            Ok(BrowseModelCardResultLinesItem {
                check: line.check.as_str().to_owned(),
                label: line.label,
                verdict: convert(&line.verdict)?,
                note: line.note,
            })
        })
        .collect()
}

pub fn test_card(input: BrowseTestCardInput) -> Outcome<BrowseTestCardResult> {
    let card = browser::test_card(&input.test, input.provider.as_deref());
    Ok(BrowseTestCardResult {
        lines: card
            .lines
            .into_iter()
            .map(|line| BrowseTestCardResultLinesItem {
                check: line.check.as_str().to_owned(),
                label: line.label,
                verdict: line.verdict.map(|verdict| match verdict {
                    CheckVerdict::Pass => BrowseTestCardResultLinesItemVerdict::Pass,
                    CheckVerdict::Fail => BrowseTestCardResultLinesItemVerdict::Fail,
                    CheckVerdict::NA => BrowseTestCardResultLinesItemVerdict::NA,
                }),
                note: line.note,
            })
            .collect(),
        state: card.state.as_ref().map(state_result),
        spent: card.spent,
    })
}

pub fn row_prices(input: BrowseRowPricesInput) -> Outcome<BrowseRowPricesResult> {
    Ok(BrowseRowPricesResult {
        prices: input
            .rows
            .iter()
            .map(|row| {
                let prices = browser::row_prices(row.prompt, row.completion);
                BrowseRowPricesResultPricesItem {
                    prompt: prices.prompt,
                    completion: prices.completion,
                }
            })
            .collect(),
    })
}

/// The row keys each search leaves.
pub fn model_search(input: BrowseModelSearchInput) -> Outcome<BrowseModelSearchResult> {
    Ok(BrowseModelSearchResult {
        found: input
            .searches
            .iter()
            .map(|search| {
                browser::search_models(
                    &input.models,
                    &ModelSearch {
                        query: search.query.clone(),
                        tools: search.tools,
                    },
                )
                .into_iter()
                .map(|model| model.id)
                .collect()
            })
            .collect(),
    })
}

/// One model's row, facts, record and action.
pub fn model_card(input: BrowseModelCardInput) -> Outcome<BrowseModelCardResult> {
    let record = input.record.as_ref().map(record_of).transpose()?;
    let hosts = input
        .detail
        .as_ref()
        .and_then(|detail| detail.hosts.as_ref())
        .map_or_else(Vec::new, |hosts| browser::model_hosts(hosts));
    Ok(BrowseModelCardResult {
        tag: browser::model_tag(&input.model, record.as_ref(), input.testing),
        row: browser::row_facts(&input.model),
        facts: browser::model_facts(&input.model, input.detail.as_ref())
            .into_iter()
            .map(|fact| BrowseModelCardResultFactsItem {
                label: fact.label,
                text: fact.text,
                date: fact.date,
            })
            .collect(),
        hosts: hosts.into_iter().map(|host| host.name).collect(),
        lines: match &record {
            Some(record) => lines_result(record)?,
            None => Vec::new(),
        },
        action: action_result(&browser::model_action(
            &input.model,
            record.as_ref(),
            input.running.as_deref(),
        )),
    })
}

/// A browser for one scripted read.
struct StepBrowser {
    models: Vec<BrowseModel>,
    list: Arc<ScriptedProviderList>,
    detail: Option<BrowseDetail>,
    meanwhile: Option<Vec<ProviderEntry>>,
    asked: Mutex<Option<String>>,
}

impl Browser for StepBrowser {
    fn list(&self, _fresh: bool) -> BoxFuture<'_, Result<Option<Vec<BrowseModel>>, KindError>> {
        let models = self.models.clone();
        Box::pin(async move { Ok(Some(models)) })
    }

    fn detail<'a>(
        &'a self,
        id: &'a str,
        _cancel: &'a CancelToken,
    ) -> BoxFuture<'a, Result<Option<BrowseDetail>, KindError>> {
        Box::pin(async move {
            *self
                .asked
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(id.to_owned());
            if let Some(entries) = &self.meanwhile {
                self.list.set(entries.clone());
            }
            match &self.detail {
                Some(detail) => Ok(Some(detail.clone())),
                None => Err(KindError::Message("Not read.".to_owned())),
            }
        })
    }
}

/// Each read is of the entry as listed then.
async fn drive(input: &BrowseModelDetailsInput) -> Outcome<Vec<BrowseModelDetailsResultReadsItem>> {
    let scripted = Arc::new(ScriptedProviderList::new(input.entries.clone()));
    let list: Arc<dyn ProviderList> = scripted.clone();
    let keys = ScriptedEntryKeys::new();
    let registry = EntryRegistry::new(list, &keys);
    let details = ModelDetails::new(runtime());
    let mut reads = Vec::new();
    for step in &input.steps {
        match step {
            BrowseModelDetailsInputStepsItem::List(held) => scripted.set(held.entries.clone()),
            BrowseModelDetailsInputStepsItem::Rekey(held) => {
                keys.set(&held.entry, KeyAnswer::None);
            }
            BrowseModelDetailsInputStepsItem::Read(held) => {
                let Some(incarnation) = registry.incarnation(&held.entry) else {
                    registry.dispose();
                    return Err(format!("No entry {}.", held.entry));
                };
                let page = Arc::new(StepBrowser {
                    models: input.models.clone(),
                    list: Arc::clone(&scripted),
                    detail: held.detail.clone(),
                    meanwhile: held.meanwhile.clone(),
                    asked: Mutex::new(None),
                });
                let browser: Arc<dyn Browser> = page.clone();
                let answer = details.read(&incarnation, browser, &held.key).await;
                let asked = page
                    .asked
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone();
                let (answer, detail) = match answer {
                    DetailRead::Shown(detail) => {
                        (BrowseModelDetailsResultReadsItemAnswer::Shown, Some(detail))
                    }
                    DetailRead::Failed => (BrowseModelDetailsResultReadsItemAnswer::Failed, None),
                    DetailRead::Changed => (BrowseModelDetailsResultReadsItemAnswer::Gone, None),
                };
                reads.push(BrowseModelDetailsResultReadsItem {
                    answer,
                    detail,
                    asked,
                });
            }
        }
    }
    registry.dispose();
    Ok(reads)
}

pub fn model_details(input: BrowseModelDetailsInput) -> Outcome<BrowseModelDetailsResult> {
    let reads = block_on(drive(&input))??;
    Ok(BrowseModelDetailsResult { reads })
}
