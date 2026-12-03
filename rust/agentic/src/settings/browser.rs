//! What a model browser shows of the listed models.

use nyaaai_contract::number::fixed_text;
use nyaaai_contract::shapes::model::{
    BrowseDetail, BrowseModel, BrowseModelPrice, BrowseModelTools, CacheFound, CacheMode,
    CheckVerdict, ProviderRow, TestChecks,
};
use nyaaai_contract::shapes::settings::{
    Check, CheckState, TestOutcome, TestVerdict, TestVerdictFailedGate, TestView, TestViewChecks,
};
use nyaaai_contract::shapes::step::ApiFamily;
use nyaaai_contract::text::{ascii_lower, trim_text};

use crate::usage::text::{cost_text, tokens_text, usd};

use super::models::RecordView;
use super::provider_rows::{StateText, Tone};
use super::text::{RefusalAbout, RefusalCode, refusal_text, status_text};

/// A dot between parts.
const DOT: &str = " \u{b7} ";

/// An arrow before the outputs.
const ARROW: &str = " \u{2192} ";

pub const CHECKS: [Check; 5] = Check::ALL;

/// The text of each check, as a host lists them.
pub const CHECK_TEXTS: [(Check, &str); 5] = [
    (Check::ToolPlus, "Tool+"),
    (Check::Recovery, "Bad-argument recovery"),
    (Check::Reasoning, "Reasoning passed back"),
    (Check::Schema, "Schema"),
    (Check::Cache, "Cache"),
];

fn check_text(check: Check) -> &'static str {
    CHECK_TEXTS
        .iter()
        .find(|(held, _)| *held == check)
        .map_or("", |(_, text)| *text)
}

/// Parameters the library sends.
pub const SENT_PARAMETERS: [&str; 4] = [
    "tools",
    "structured_outputs",
    "structured_output",
    "reasoning",
];

/// An upper estimate of one test's tokens.
const TEST_PROMPT_TOKENS: f64 = 240_000.0;
const TEST_COMPLETION_TOKENS: f64 = 55_000.0;

fn api_text(family: ApiFamily) -> &'static str {
    match family {
        ApiFamily::ChatCompletions => "Chat Completions",
        ApiFamily::Responses => "Responses",
        ApiFamily::Messages => "Messages",
        ApiFamily::GenerateContent => "generateContent",
    }
}

fn cache_text(cache: CacheMode) -> &'static str {
    match cache {
        CacheMode::Implicit => "Implicit",
        CacheMode::Explicit => "Explicit",
    }
}

fn check_verdict(checks: &TestChecks, check: Check) -> CheckVerdict {
    match check {
        Check::ToolPlus => checks.tool_plus,
        Check::Recovery => checks.recovery,
        Check::Reasoning => checks.reasoning,
        Check::Schema => checks.schema,
        Check::Cache => CheckVerdict::NA,
    }
}

/// A search over the rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelSearch {
    pub query: String,
    /// Only models that take tools.
    pub tools: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFact {
    pub label: String,
    pub text: String,
    /// `YYYY-MM-DD`, after the text.
    pub date: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLine {
    pub check: Check,
    pub label: String,
    pub verdict: CheckVerdict,
    /// Blank when the verdict says it.
    pub note: String,
}

/// With no verdict it runs or waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckLine {
    pub check: Check,
    pub label: String,
    pub verdict: Option<CheckVerdict>,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestCard {
    pub lines: Vec<CheckLine>,
    /// How it ended, unless by an error.
    pub state: Option<StateText>,
    /// The cost, unless free.
    pub spent: Option<String>,
}

/// USD per million tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowPrices {
    pub prompt: String,
    pub completion: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestOffer {
    /// What the action says.
    pub text: String,
    pub free: bool,
    /// No other test runs.
    pub ready: bool,
    /// The cost, or the test that runs.
    pub note: Option<StateText>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelAction {
    /// The verdict, or why no test.
    pub state: Option<StateText>,
    /// The record's cost, unless free.
    pub spent: Option<String>,
    /// It can be added with no test.
    pub add: bool,
    pub test: Option<TestOffer>,
}

/// Matches the label and the display id.
pub fn search_models(models: &[BrowseModel], search: &ModelSearch) -> Vec<BrowseModel> {
    let needle = ascii_lower(trim_text(&search.query));
    models
        .iter()
        .filter(|model| {
            (!search.tools || model.tools == BrowseModelTools::Ok)
                && (ascii_lower(&model.label).contains(&needle)
                    || ascii_lower(&model.display).contains(&needle))
        })
        .cloned()
        .collect()
}

/// A row's one word; blank when untested.
pub fn model_tag(model: &BrowseModel, record: Option<&RecordView>, testing: bool) -> String {
    if testing {
        return "testing".to_owned();
    }
    if model.curated {
        return "curated".to_owned();
    }
    let Some(record) = record else {
        return String::new();
    };
    if record.added {
        return "added".to_owned();
    }
    if matches!(record.verdict, TestVerdict::Passed(_)) {
        "tested".to_owned()
    } else {
        "tested, failed".to_owned()
    }
}

/// A row's price and context.
pub fn row_facts(model: &BrowseModel) -> String {
    let mut facts: Vec<String> = Vec::new();
    if let BrowseModelPrice::Object(price) = &model.price {
        facts.push(if is_free(&model.price) {
            "free".to_owned()
        } else {
            format!("{} / {}", usd(price.prompt.0), usd(price.completion.0))
        });
    }
    if let Some(context) = model.context {
        facts.push(tokens_text(context));
    }
    facts.join(DOT)
}

fn push_fact(facts: &mut Vec<ModelFact>, label: &str, text: Option<String>) {
    if let Some(text) = text
        && !text.is_empty()
    {
        facts.push(ModelFact {
            label: label.to_owned(),
            text,
            date: None,
        });
    }
}

/// The model's facts, then its detail's.
pub fn model_facts(model: &BrowseModel, detail: Option<&BrowseDetail>) -> Vec<ModelFact> {
    let mut facts: Vec<ModelFact> = Vec::new();
    push_fact(&mut facts, "Context", model.context.map(tokens_text));
    if let BrowseModelPrice::Object(price) = &model.price {
        push_fact(&mut facts, "In $/M", Some(range_text(price.prompt, " to ")));
        push_fact(
            &mut facts,
            "Out $/M",
            Some(range_text(price.completion, " to ")),
        );
    }
    if !model.inputs.is_empty() {
        push_fact(
            &mut facts,
            "Modality",
            Some(format!(
                "{}{}{}",
                model.inputs.join(" + "),
                ARROW,
                model.outputs.join(" + ")
            )),
        );
    }
    push_fact(
        &mut facts,
        "API",
        model.family.map(|family| api_text(family).to_owned()),
    );
    let Some(detail) = detail else {
        return facts;
    };
    push_fact(&mut facts, "Max out", detail.max_output.map(tokens_text));
    push_fact(
        &mut facts,
        "Efforts",
        detail.efforts.as_ref().map(|held| held.join(", ")),
    );
    push_fact(
        &mut facts,
        "Tool choice",
        detail.choice.as_ref().map(|held| held.join(", ")),
    );
    push_fact(
        &mut facts,
        "Cache",
        detail.cache.map(|cache| cache_text(cache).to_owned()),
    );
    if let Some(retention) = &detail.retention {
        if !retention.zdr {
            push_fact(&mut facts, "ZDR", Some("No".to_owned()));
        } else if let Some(until) = &retention.until {
            facts.push(ModelFact {
                label: "ZDR".to_owned(),
                text: "Until".to_owned(),
                date: Some(until.clone()),
            });
        } else {
            push_fact(&mut facts, "ZDR", Some("Yes".to_owned()));
        }
    }
    facts
}

/// Zero-retention hosts first.
pub fn model_hosts(hosts: &[ProviderRow]) -> Vec<ProviderRow> {
    hosts
        .iter()
        .filter(|host| host.zdr)
        .chain(hosts.iter().filter(|host| !host.zdr))
        .cloned()
        .collect()
}

pub fn record_lines(checks: &TestChecks, cache: CacheFound) -> Vec<RecordLine> {
    CHECKS
        .iter()
        .map(|check| {
            let label = check_text(*check).to_owned();
            if *check == Check::Cache {
                let verdict = if cache == CacheFound::None {
                    CheckVerdict::NA
                } else {
                    CheckVerdict::Pass
                };
                return RecordLine {
                    check: *check,
                    label,
                    verdict,
                    note: cache.as_str().to_owned(),
                };
            }
            let verdict = check_verdict(checks, *check);
            let note = if verdict == CheckVerdict::NA {
                "n/a".to_owned()
            } else {
                String::new()
            };
            RecordLine {
                check: *check,
                label,
                verdict,
                note,
            }
        })
        .collect()
}

/// Why a model cannot be tested, judged before its key.
pub fn test_block(model: &BrowseModel, verdict: Option<&TestVerdict>) -> Option<RefusalCode> {
    let final_read = verdict
        .is_some_and(|held| model.retestable.is_none() || matches!(held, TestVerdict::Passed(_)));
    if model.curated || final_read {
        return Some(RefusalCode::Untestable);
    }
    match model.tools {
        BrowseModelTools::None => Some(RefusalCode::NoTools),
        BrowseModelTools::NoZdrHost => Some(RefusalCode::NoZdrHost),
        BrowseModelTools::Ok => None,
    }
}

/// What a person can do with a model; `running` is the label a test runs for.
pub fn model_action(
    model: &BrowseModel,
    record: Option<&RecordView>,
    running: Option<&str>,
) -> ModelAction {
    if model.curated {
        return ModelAction {
            state: Some(StateText {
                tone: None,
                text: Some("Curated".to_owned()),
            }),
            ..ModelAction::default()
        };
    }
    let blocked = test_block(model, record.map(|held| &held.verdict));
    let free = is_free(&model.price);
    let test = TestOffer {
        text: if free {
            "Test and Add"
        } else {
            "$ Test and Add"
        }
        .to_owned(),
        free,
        ready: running.is_none(),
        note: None,
    };
    if let Some(record) = record {
        return ModelAction {
            state: Some(record_state(&record.verdict, record.added)),
            spent: (model.price != BrowseModelPrice::Free)
                .then(|| cost_text(record.cost, record.estimated)),
            add: matches!(record.verdict, TestVerdict::Passed(_)) && !record.added,
            test: blocked.is_none().then_some(test),
        };
    }
    if let Some(blocked) = blocked {
        let text = if blocked == RefusalCode::NoZdrHost {
            "No zero-retention host takes tools.".to_owned()
        } else {
            refusal_text(blocked, &RefusalAbout::default())
        };
        return ModelAction {
            state: Some(StateText {
                tone: None,
                text: Some(text),
            }),
            ..ModelAction::default()
        };
    }
    let note = match running {
        Some(label) => Some(StateText {
            tone: None,
            text: Some(format!("Testing {label}")),
        }),
        None => cost_note(&model.price),
    };
    ModelAction {
        test: Some(TestOffer { note, ..test }),
        ..ModelAction::default()
    }
}

/// What a running or ended test says; `provider` is its label.
pub fn test_card(test: &TestView, provider: Option<&str>) -> TestCard {
    let mut lines = Vec::new();
    for check in CHECKS {
        let state = check_state(&test.checks, check);
        let count = format!("{}/{}", state.passed, state.done);
        let label = check_text(check).to_owned();
        let verdict = state.verdict;
        let note = match verdict {
            None if state.done == 0 => String::new(),
            None => count,
            Some(CheckVerdict::NA) => "n/a".to_owned(),
            Some(_) => count,
        };
        lines.push(CheckLine {
            check,
            label,
            verdict,
            note,
        });
    }
    let state = test
        .outcome
        .as_ref()
        .and_then(|outcome| outcome_state(outcome, provider));
    let cost = cost_text(test.spent, test.estimated);
    let spent = if test.free.is_some() {
        None
    } else if test.outcome.is_none() {
        Some(format!("{cost} so far"))
    } else {
        Some(cost)
    };
    TestCard {
        lines,
        state,
        spent,
    }
}

/// A table row's prices; blank when unknown.
pub fn row_prices(prompt: Option<(f64, f64)>, completion: Option<(f64, f64)>) -> RowPrices {
    if let (Some(prompt), Some(completion)) = (prompt, completion)
        && range_is_free(prompt)
        && range_is_free(completion)
    {
        return RowPrices {
            prompt: "free".to_owned(),
            completion: "free".to_owned(),
        };
    }
    RowPrices {
        prompt: prompt.map_or_else(String::new, |held| range_text(held, "-")),
        completion: completion.map_or_else(String::new, |held| range_text(held, "-")),
    }
}

fn check_state(checks: &TestViewChecks, check: Check) -> &CheckState {
    match check {
        Check::ToolPlus => &checks.tool_plus,
        Check::Recovery => &checks.recovery,
        Check::Reasoning => &checks.reasoning,
        Check::Schema => &checks.schema,
        Check::Cache => &checks.cache,
    }
}

fn outcome_state(outcome: &TestOutcome, provider: Option<&str>) -> Option<StateText> {
    match outcome {
        TestOutcome::Tested(held) => Some(record_state(&held.verdict, true)),
        TestOutcome::Cancelled(_) => Some(StateText {
            tone: None,
            text: Some("Cancelled".to_owned()),
        }),
        TestOutcome::Unavailable(held) => Some(StateText {
            tone: Some(Tone::Bad),
            text: Some(status_text(held.status, false).to_owned()),
        }),
        TestOutcome::Refused(held) => {
            let about = RefusalAbout {
                provider: provider.map(str::to_owned),
                ..RefusalAbout::default()
            };
            Some(StateText {
                tone: Some(Tone::Bad),
                text: Some(refusal_text(held.code, &about)),
            })
        }
        TestOutcome::Error(held) => held.reason.clone().map(|reason| StateText {
            tone: Some(Tone::Bad),
            text: Some(reason),
        }),
    }
}

fn record_state(verdict: &TestVerdict, added: bool) -> StateText {
    match verdict {
        TestVerdict::Failed(held) => StateText {
            tone: Some(Tone::Bad),
            text: Some(format!(
                "Not added: {} failed",
                check_text(gate_check(held.gate))
            )),
        },
        TestVerdict::Passed(_) => StateText {
            tone: Some(Tone::Ok),
            text: Some(if added { "Added" } else { "Passed" }.to_owned()),
        },
    }
}

fn gate_check(gate: TestVerdictFailedGate) -> Check {
    match gate {
        TestVerdictFailedGate::ToolPlus => Check::ToolPlus,
        TestVerdictFailedGate::Recovery => Check::Recovery,
        TestVerdictFailedGate::Reasoning => Check::Reasoning,
    }
}

/// A free kind needs no note.
fn cost_note(price: &BrowseModelPrice) -> Option<StateText> {
    let price_object = match price {
        BrowseModelPrice::Free => return None,
        BrowseModelPrice::Unknown => {
            return Some(StateText {
                tone: Some(Tone::Warn),
                text: Some("Testing will cost an unknown amount".to_owned()),
            });
        }
        BrowseModelPrice::Object(held) => held,
    };
    if is_free(price) {
        return Some(StateText {
            tone: None,
            text: Some("Testing is free".to_owned()),
        });
    }
    let cost = (TEST_PROMPT_TOKENS * price_object.prompt.1
        + TEST_COMPLETION_TOKENS * price_object.completion.1)
        / 1_000_000.0;
    Some(StateText {
        tone: Some(Tone::Warn),
        text: Some(if cost < 0.005 {
            "Testing will cost less than $0.01".to_owned()
        } else {
            format!("Testing will cost about {}", usd(cost))
        }),
    })
}

fn is_free(price: &BrowseModelPrice) -> bool {
    match price {
        BrowseModelPrice::Free => true,
        BrowseModelPrice::Unknown => false,
        BrowseModelPrice::Object(held) => [
            held.prompt.0,
            held.prompt.1,
            held.completion.0,
            held.completion.1,
        ]
        .iter()
        .all(|each| *each == 0.0),
    }
}

/// A range all zero.
fn range_is_free((low, high): (f64, f64)) -> bool {
    low == 0.0 && high == 0.0
}

fn range_text((low, high): (f64, f64), between: &str) -> String {
    if low == high {
        fixed_text(low, 2)
    } else {
        format!("{}{between}{}", fixed_text(low, 2), fixed_text(high, 2))
    }
}
