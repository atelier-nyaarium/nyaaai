//! One model test on the command line; the key comes on stdin.

use std::io::{self, BufRead};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use nyaaai_agentic::fetch::ReqwestFetch;
use nyaaai_agentic::model_test::test_model::test_model;
use nyaaai_agentic::model_test::tools::tester_tools;
use nyaaai_agentic::model_test::types::{
    ModelTestDeps, ModelTestResult, ModelTestRun, TestError, TestState,
};
use nyaaai_agentic::models::curated::MODELS;
use nyaaai_agentic::provider::incarnation::EntryRegistry;
use nyaaai_agentic::provider::kind::{CatalogDeps, KINDS, KindDeps, Route};
use nyaaai_agentic::transport::{Forbidden, KeySource};
use nyaaai_contract::cancel::{CancelToken, Unsubscribe};
use nyaaai_contract::entry_keys::{EntryKeys, KeyAnswer};
use nyaaai_contract::fetch::Fetch;
use nyaaai_contract::future::BoxFuture;
use nyaaai_contract::id::{Ids, RandomIds};
use nyaaai_contract::json::{Object, Value, parse_json, stringify_json};
use nyaaai_contract::model_registry::{ModelRegistry, Recorded};
use nyaaai_contract::provider_list::ProviderList;
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::model::{CheckVerdict, ModelRow, StoredRegistry, TestRecord};
use nyaaai_contract::shapes::provider::{EntryFields, ProviderEntry};
use nyaaai_contract::shapes::settings::Check;
use nyaaai_contract::time::{Scheduler, SystemScheduler};
use tokio::runtime::Handle;

pub const USAGE: &str = "nyaaai test-model --entry <provider entry json file> --model <row key> [--only a,b] [--runs n]";

////////////////////////////////
//  Interfaces & Types

#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub entry: PathBuf,
    pub model: String,
    pub only: Option<Vec<Check>>,
    pub runs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stream {
    Out,
    Err,
}

pub type Say = Arc<dyn Fn(Stream, &str) + Send + Sync>;

pub struct Ports {
    pub runtime: Handle,
    pub fetch: Arc<dyn Fetch>,
    pub scheduler: Arc<dyn Scheduler>,
    pub say: Say,
}

/// The one entry, as list and key store; no key or record is kept.
struct Alone(ProviderEntry);

/// The curated rows; nothing is recorded.
struct Curated;

/// The line read from stdin; empty is no key.
struct StdinKey(Option<String>);

////////////////////////////////
//  Constants

const FAILED: u8 = 1;

const REFUSED: u8 = 2;

const CANCELLED: u8 = 130;

////////////////////////////////
//  Functions & Helpers

impl ProviderList for Alone {
    fn entries(&self) -> Vec<ProviderEntry> {
        vec![self.0.clone()]
    }

    fn on_change(&self, _listener: Box<dyn Fn() + Send + Sync>) -> Unsubscribe {
        Box::new(|| {})
    }
}

impl EntryKeys for Alone {
    fn get(&self, _id: &str) -> BoxFuture<'_, KeyAnswer> {
        Box::pin(async { KeyAnswer::None })
    }

    fn on_change(&self, _listener: Box<dyn Fn(&str) + Send + Sync>) -> Unsubscribe {
        Box::new(|| {})
    }
}

impl ModelRegistry for Curated {
    fn rows(&self) -> Vec<ModelRow> {
        MODELS.clone()
    }

    fn stored(&self) -> StoredRegistry {
        StoredRegistry {
            tested: Default::default(),
            added: Default::default(),
            hidden: Vec::new(),
        }
    }

    fn record(
        &self,
        _entry: &str,
        _id: &str,
        _record: TestRecord,
        _cancel: &CancelToken,
    ) -> BoxFuture<'_, Recorded> {
        Box::pin(async { Recorded::Refused("The command stores nothing.".to_owned()) })
    }

    fn on_change(&self, _listener: Box<dyn Fn() + Send + Sync>) -> Unsubscribe {
        Box::new(|| {})
    }
}

impl KeySource for StdinKey {
    fn get(&self) -> BoxFuture<'_, Result<Option<String>, Forbidden>> {
        let key = self.0.clone();
        Box::pin(async move { Ok(key) })
    }
}

pub fn parse(args: &[String]) -> Result<Asked, String> {
    let mut args = args.iter();
    let mut entry: Option<PathBuf> = None;
    let mut model: Option<String> = None;
    let mut only: Option<Vec<Check>> = None;
    let mut runs: Option<u64> = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--entry" => entry = Some(PathBuf::from(value)),
            "--model" => model = Some(value.clone()),
            "--only" => {
                let checks = value
                    .split(',')
                    .map(|name| Check::parse(name).ok_or(format!("unknown check {name}")))
                    .collect::<Result<Vec<_>, _>>()?;
                only = Some(checks);
            }
            "--runs" => {
                let count = value
                    .parse::<u64>()
                    .ok()
                    .filter(|count| *count >= 1)
                    .ok_or(format!("--runs needs a whole number from 1: {value}"))?;
                runs = Some(count);
            }
            _ => return Err(format!("unknown flag {flag}")),
        }
    }
    Ok(Asked {
        entry: entry.ok_or("--entry is needed")?,
        model: model.ok_or("--model is needed")?,
        only,
        runs,
    })
}

/// One line, its line break dropped.
pub fn key_of(line: &str) -> Option<String> {
    let key = line.strip_suffix('\n').unwrap_or(line);
    let key = key.strip_suffix('\r').unwrap_or(key);
    (!key.is_empty()).then(|| key.to_owned())
}

pub fn entry_of(text: &str) -> Result<ProviderEntry, String> {
    let value = parse_json(text).ok_or("The entry file is not JSON.")?;
    ProviderEntry::decode(&value).map_err(|refused| format!("The entry file is refused: {refused}"))
}

pub fn exit_of(ran: &Result<ModelTestResult, TestError>) -> u8 {
    match ran {
        Ok(ModelTestResult::Completed(record)) => {
            let checks = &record.checks;
            let verdicts = [
                checks.tool_plus,
                checks.recovery,
                checks.reasoning,
                checks.schema,
            ];
            u8::from(verdicts.contains(&CheckVerdict::Fail)) * FAILED
        }
        Ok(ModelTestResult::Cancelled) => CANCELLED,
        Ok(ModelTestResult::Unavailable(_)) | Err(_) => REFUSED,
    }
}

pub fn result_json(result: &ModelTestResult) -> Value {
    let mut held = Object::new();
    match result {
        ModelTestResult::Completed(record) => {
            held.insert("kind", Value::from("completed"));
            held.insert("record", record.encode());
        }
        ModelTestResult::Unavailable(status) => {
            held.insert("kind", Value::from("unavailable"));
            held.insert("status", status.encode());
        }
        ModelTestResult::Cancelled => held.insert("kind", Value::from("cancelled")),
    }
    Value::Object(held)
}

pub fn state_json(state: &TestState) -> Value {
    let mut held = Object::new();
    held.insert("checks", state.checks.encode());
    if let Some(check) = state.current {
        held.insert("current", Value::from(check.as_str()));
    }
    held.insert("spent", Value::Number(state.spent));
    held.insert("estimated", Value::Bool(state.estimated));
    Value::Object(held)
}

fn deps_of(
    ports: &Ports,
    entry: &ProviderEntry,
    key: Option<String>,
) -> Result<ModelTestDeps, String> {
    let entries = EntryRegistry::new(Arc::new(Alone(entry.clone())), &Alone(entry.clone()));
    let incarnation = entries
        .incarnation(&entry.id)
        .ok_or("The entry makes no incarnation.")?;
    let kind = KINDS
        .iter()
        .find(|held| held.kind() == entry.kind)
        .cloned()
        .ok_or("The entry's kind is unknown.")?;
    let said = Arc::clone(&ports.say);
    let log: Arc<dyn Fn(&str) + Send + Sync> =
        Arc::new(move |line: &str| said(Stream::Err, &format!("log: {line}")));
    let deps = KindDeps {
        runtime: ports.runtime.clone(),
        fetch: Arc::clone(&ports.fetch),
        scheduler: Arc::clone(&ports.scheduler),
        log: Arc::clone(&log),
        user_agent: concat!("nyaaai/", env!("CARGO_PKG_VERSION")).to_owned(),
        base_url: None,
        budgets: None,
    };
    let fields = EntryFields {
        kind: entry.kind,
        label: entry.label.clone(),
        plan: entry.plan,
        url: entry.url.clone(),
        extra_usage: entry.extra_usage,
    };
    let transport = kind.transport(&fields, Arc::new(StdinKey(key)), &deps)?;
    let catalog = kind.catalog(
        entry,
        Arc::clone(&transport),
        CatalogDeps {
            runtime: ports.runtime.clone(),
            scheduler: Arc::clone(&ports.scheduler),
            budgets: None,
            rows: Arc::new(Curated),
            refreshed: Arc::new(|| {}),
        },
    );
    let route = Route {
        transport: Arc::clone(&transport),
        catalog,
    };
    let tester = kind
        .tester(entry, &route, &deps)
        .ok_or("The entry's kind has no tester.")?;
    let clock = Arc::clone(&ports.scheduler);
    Ok(ModelTestDeps {
        incarnation,
        kind,
        deps,
        transport,
        tester: Arc::from(tester),
        tools: tester_tools(),
        now: Arc::new(move || clock.now_ms()),
        ids: Arc::new(RandomIds) as Arc<dyn Ids + Send + Sync>,
        log: Some(log),
        scheduler: Arc::clone(&ports.scheduler),
        turn_ms: None,
        schema_ms: None,
        meter: None,
    })
}

/// The exit code; the result goes to stdout, the rest to stderr.
pub async fn test_entry(
    asked: &Asked,
    entry: &ProviderEntry,
    key: Option<String>,
    ports: Ports,
    cancel: CancelToken,
) -> u8 {
    let d = match deps_of(&ports, entry, key) {
        Ok(d) => d,
        Err(message) => {
            (ports.say)(Stream::Err, &message);
            return REFUSED;
        }
    };
    let said = Arc::clone(&ports.say);
    let run = ModelTestRun {
        cancel,
        progress: Some(Arc::new(move |state: &TestState| {
            said(Stream::Err, &stringify_json(&state_json(state)));
        })),
        only: asked.only.clone(),
        runs: asked.runs,
    };
    let ran = test_model(&asked.model, run, d).await;
    match &ran {
        Ok(result) => (ports.say)(Stream::Out, &stringify_json(&result_json(result))),
        Err(error) => (ports.say)(Stream::Err, &error.to_string()),
    }
    exit_of(&ran)
}

fn tested(args: &[String]) -> Result<u8, String> {
    let asked = parse(args)?;
    let text = std::fs::read_to_string(&asked.entry)
        .map_err(|error| format!("{}: {error}", asked.entry.display()))?;
    let entry = entry_of(&text)?;
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|error| format!("stdin: {error}"))?;
    let key = key_of(&line);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let scheduler: Arc<dyn Scheduler> = Arc::new(SystemScheduler::new(runtime.handle().clone()));
    let fetch = ReqwestFetch::new(Arc::clone(&scheduler)).map_err(|error| format!("{error:?}"))?;
    let ports = Ports {
        runtime: runtime.handle().clone(),
        fetch: Arc::new(fetch),
        scheduler,
        say: Arc::new(|stream, line| match stream {
            Stream::Out => println!("{line}"),
            Stream::Err => eprintln!("{line}"),
        }),
    };
    // Safe Rust cannot catch Ctrl-C; the signal ends the process.
    let cancel = CancelToken::new();
    Ok(runtime.block_on(test_entry(&asked, &entry, key, ports, cancel)))
}

pub fn run(args: &[String]) -> ExitCode {
    ExitCode::from(tested(args).unwrap_or_else(|message| {
        eprintln!("{message}");
        REFUSED
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use nyaaai_contract::shapes::model::{
        CacheFound, ModelStatus, TestChecks, TestRecordVerifiedPrice,
    };
    use nyaaai_contract::shapes::provider::ProviderKindName;
    use nyaaai_testkit::scheduler::{FakeScheduler, TimerWheel};
    use nyaaai_testkit::scripted_fetch::ScriptedFetch;

    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn record(verdicts: [CheckVerdict; 4]) -> ModelTestResult {
        let [tool_plus, recovery, reasoning, schema] = verdicts;
        ModelTestResult::Completed(TestRecord {
            label: "Fake".to_owned(),
            date: "2026-01-01".to_owned(),
            cost: 0.0,
            estimated: None,
            checks: TestChecks {
                tool_plus,
                recovery,
                reasoning,
                schema,
            },
            reasoning: false,
            cache: CacheFound::None,
            verified_price: TestRecordVerifiedPrice {
                prompt: 0.0,
                completion: 0.0,
            },
        })
    }

    #[test]
    fn parses_flags_and_refuses_the_rest() {
        assert_eq!(
            parse(&args(
                "--entry e.json --model openrouter:fake/m --only toolPlus,cache --runs 2"
            )),
            Ok(Asked {
                entry: PathBuf::from("e.json"),
                model: "openrouter:fake/m".to_owned(),
                only: Some(vec![Check::ToolPlus, Check::Cache]),
                runs: Some(2),
            })
        );
        for refused in [
            "--model m",
            "--entry e.json",
            "--entry e.json --model m --only nope",
            "--entry e.json --model m --runs 0",
            "--entry e.json --model m --key sk-fake",
            "--entry e.json --model",
            "stray --entry e.json --model m",
        ] {
            assert!(parse(&args(refused)).is_err(), "{refused}");
        }
        assert_eq!(key_of("sk-fake-key\r\n"), Some("sk-fake-key".to_owned()));
        assert_eq!(key_of("\n"), None);
    }

    #[test]
    fn maps_each_ending_to_its_exit() {
        use CheckVerdict::{Fail, NA, Pass};
        let ended = [
            (Ok(record([Pass, Pass, NA, Pass])), 0),
            (Ok(record([NA, NA, NA, NA])), 0),
            (Ok(record([Pass, Fail, NA, Pass])), 1),
            (Ok(ModelTestResult::Unavailable(ModelStatus::NoZdrHost)), 2),
            (Ok(ModelTestResult::Cancelled), 130),
            (Err(TestError::Message("Failed with 402".to_owned())), 2),
        ];
        for (ran, code) in ended {
            assert_eq!(exit_of(&ran), code, "{ran:?}");
        }
        assert_eq!(
            stringify_json(&result_json(&ModelTestResult::Unavailable(
                ModelStatus::NoZdrHost
            ))),
            "{\"kind\":\"unavailable\",\"status\":\"noZdrHost\"}"
        );
    }

    /// The real kind, catalog and tester, over a script that answers nothing.
    #[test]
    fn composes_the_entry_and_never_prints_the_key() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime builds");
        let scheduler = Arc::new(FakeScheduler::new(Arc::new(TimerWheel::new(0))));
        let fetch = Arc::new(ScriptedFetch::new(Vec::new(), Arc::clone(&scheduler)));
        let lines = Arc::new(Mutex::new(Vec::new()));
        let told = Arc::clone(&lines);
        let ports = Ports {
            runtime: runtime.handle().clone(),
            fetch: Arc::clone(&fetch) as Arc<dyn Fetch>,
            scheduler,
            say: Arc::new(move |stream, line: &str| {
                told.lock()
                    .expect("unpoisoned")
                    .push((stream, line.to_owned()));
            }),
        };
        let entry = ProviderEntry {
            id: "e1".to_owned(),
            kind: ProviderKindName::Openrouter,
            label: "OpenRouter".to_owned(),
            plan: None,
            url: None,
            extra_usage: None,
        };
        let asked = parse(&args("--entry e.json --model openrouter:fake/model-1")).expect("parses");
        let code = runtime.block_on(test_entry(
            &asked,
            &entry,
            key_of("sk-fake-stdin-key\n"),
            ports,
            CancelToken::new(),
        ));
        assert_eq!(code, REFUSED);
        assert!(!fetch.requests().is_empty());
        let lines = lines.lock().expect("unpoisoned");
        assert!(
            lines
                .iter()
                .all(|(_, line)| !line.contains("sk-fake-stdin-key"))
        );
    }
}
