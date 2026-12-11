//! Handoff cases.

use std::io;

use nyaaai_contract::handoff::handoff_text;
use nyaaai_contract::id::CountedIds;
use nyaaai_contract::json::{Object, Value, canonical_json, parse_json, stringify_json};
use nyaaai_contract::prompts;
use nyaaai_contract::shapes::handoff::{Handoff, HandoffMade, HandoffRefused};
use nyaaai_contract::time::SteppedClock;
use nyaaai_operator::claude::handoff::{ClaudeHandoffOptions, handoff_of_claude};
use nyaaai_operator::claude::seed::{
    ClaudeSeedOptions, claude_seed as make_claude_seed, claude_session_place,
};
use nyaaai_operator::codex::handoff::handoff_of_codex;
use nyaaai_operator::codex::rollout::codex_rollout;
use nyaaai_operator::codex::seed::codex_seed as make_codex_seed;
use nyaaai_operator::copilot::handoff::handoff_of_copilot;
use nyaaai_operator::copilot::seed::{CopilotSeedOptions, copilot_seed as make_copilot_seed};
use nyaaai_operator::handoff_reader::HandoffOptions;
use nyaaai_operator::opencode::handoff::handoff_of_open_code;
use nyaaai_operator::opencode::seed;
use nyaaai_operator::opencode::seed::{OpenCodeModel, OpenCodeSeedOptions};
use nyaaai_testkit::cases::{Outcome, failed};

use super::shapes::*;

const PATH: &str = "/sessions/old.jsonl";
const FOLDER: &str = "/work";
const NOW_MS: i64 = 1_794_535_200_000;

fn whole(text: &str) -> String {
    text.to_owned()
}

fn after_first_line(text: &str) -> String {
    text.split_once('\n')
        .map_or(text, |(_, rest)| rest)
        .to_owned()
}

fn each_line(text: &str) -> impl Iterator<Item = io::Result<String>> {
    text.split('\n')
        .map(|line| Ok::<String, io::Error>(line.to_owned()))
}

/// The events Copilot's import makes of a seed.
fn copilot_import(seed_text: &str) -> Vec<String> {
    seed_text
        .split('\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let row = parse_json(line)?;
            let mut out = Object::new();
            if row.get("type")?.as_str() == Some("session") {
                out.insert("type", Value::from("session.start"));
                let mut data = Object::new();
                data.insert("sessionId", row.get("externalId")?.clone());
                data.insert("copilotVersion", Value::from("1.0.117"));
                out.insert("data", Value::Object(data));
                return Some(stringify_json(&Value::Object(out)));
            }
            let mut data = Object::new();
            match row.get("type")?.as_str() {
                Some("tool-call") => {
                    out.insert("type", Value::from("tool.execution_start"));
                    data.insert("toolCallId", row.get("id")?.clone());
                    data.insert("toolName", row.get("name")?.clone());
                    data.insert("arguments", row.get("arguments")?.clone());
                }
                Some("tool-result") => {
                    out.insert("type", Value::from("tool.execution_complete"));
                    let success = row.get("success")?.clone();
                    data.insert("toolCallId", row.get("toolCallId")?.clone());
                    data.insert("success", success.clone());
                    if success.as_bool() == Some(true) {
                        let mut result = Object::new();
                        result.insert("content", row.get("content")?.clone());
                        data.insert("result", Value::Object(result));
                    } else {
                        data.insert("error", row.get("error")?.clone());
                    }
                }
                _ => {
                    let role = row.get("role")?.as_str()?;
                    out.insert("type", Value::from(format!("{role}.message")));
                    data.insert("messageId", row.get("id")?.clone());
                    let content = row
                        .get("content")?
                        .as_array()?
                        .first()?
                        .get("text")?
                        .clone();
                    data.insert("content", content);
                }
            }
            out.insert("data", Value::Object(data));
            out.insert("id", row.get("id")?.clone());
            out.insert("timestamp", row.get("timestamp")?.clone());
            Some(stringify_json(&Value::Object(out)))
        })
        .collect()
}

fn moved(
    cli: HandoffThereAndBackInputCli,
    handoff: &Handoff,
) -> io::Result<Result<HandoffMade, HandoffRefused>> {
    let ids = CountedIds::new("id-");
    let clock = SteppedClock::new(NOW_MS, 0);
    let options = HandoffOptions {
        path: PATH,
        max_bytes: None,
    };
    match cli {
        HandoffThereAndBackInputCli::OpenCode => {
            let seed_options = OpenCodeSeedOptions {
                ids: &ids,
                clock: &clock,
                folder: FOLDER,
                model: None,
                agent: None,
            };
            let text = seed::open_code_seed(handoff, &seed_options);
            Ok(handoff_of_open_code(&text, &options))
        }
        HandoffThereAndBackInputCli::Claude => {
            let seed_options = ClaudeSeedOptions {
                ids: &ids,
                clock: &clock,
                folder: FOLDER,
            };
            let text = make_claude_seed(handoff, &seed_options).text;
            let claude_options = ClaudeHandoffOptions {
                path: PATH,
                body_of: None,
                max_bytes: None,
            };
            handoff_of_claude(each_line(&text), &claude_options)
        }
        HandoffThereAndBackInputCli::Copilot => {
            let seed_options = CopilotSeedOptions {
                ids: &ids,
                clock: &clock,
            };
            let text = make_copilot_seed(handoff, &seed_options);
            let lines = copilot_import(&text)
                .into_iter()
                .map(Ok::<String, io::Error>);
            handoff_of_copilot(lines, &options)
        }
        HandoffThereAndBackInputCli::Codex => {
            let seed = make_codex_seed(handoff);
            let rows: Vec<String> = seed
                .items
                .into_iter()
                .map(|payload| {
                    let mut id = Object::new();
                    id.insert("turn_id", Value::from("auto-compact-0"));
                    let mut source = Object::new();
                    source.insert("id", Value::Object(id));
                    let mut metadata = Object::new();
                    metadata.insert("retained_source", Value::Object(source));
                    let mut row = Object::new();
                    row.insert("type", Value::from("response_item"));
                    row.insert("metadata", Value::Object(metadata));
                    row.insert("payload", payload);
                    stringify_json(&Value::Object(row))
                })
                .collect();
            let rollout = codex_rollout(&rows);
            let mut thread = Object::new();
            thread.insert("id", Value::from("t1"));
            thread.insert("cliVersion", Value::from("0.164.0"));
            Ok(handoff_of_codex(
                Some(&Value::Object(thread)),
                &[],
                rollout,
                &options,
            ))
        }
    }
}

pub fn of_claude(input: HandoffOfClaudeInput) -> Outcome<HandoffOfClaudeResult> {
    let whole_body: &dyn Fn(&str) -> String = &whole;
    let after_body: &dyn Fn(&str) -> String = &after_first_line;
    let body_of = match input.body_of {
        None => None,
        Some(BodyOf::Whole) => Some(whole_body),
        Some(BodyOf::AfterFirstLine) => Some(after_body),
    };
    let options = ClaudeHandoffOptions {
        path: PATH,
        body_of,
        max_bytes: input.max_bytes.map(|bytes| bytes as usize),
    };
    let lines = input.lines.into_iter().map(Ok::<String, io::Error>);
    let result = match handoff_of_claude(lines, &options).map_err(failed)? {
        Ok(made) => HandoffOfClaudeResultResult::HandoffMade(made),
        Err(refused) => HandoffOfClaudeResultResult::HandoffRefused(refused),
    };
    Ok(HandoffOfClaudeResult { result })
}

pub fn of_open_code(input: HandoffOfOpenCodeInput) -> Outcome<HandoffOfOpenCodeResult> {
    let options = HandoffOptions {
        path: PATH,
        max_bytes: None,
    };
    let result = match handoff_of_open_code(&input.text, &options) {
        Ok(made) => HandoffOfOpenCodeResultResult::HandoffMade(made),
        Err(refused) => HandoffOfOpenCodeResultResult::HandoffRefused(refused),
    };
    Ok(HandoffOfOpenCodeResult { result })
}

pub fn of_copilot(input: HandoffOfCopilotInput) -> Outcome<HandoffOfCopilotResult> {
    let options = HandoffOptions {
        path: PATH,
        max_bytes: None,
    };
    let lines = input.lines.into_iter().map(Ok::<String, io::Error>);
    let result = match handoff_of_copilot(lines, &options).map_err(failed)? {
        Ok(made) => HandoffOfCopilotResultResult::HandoffMade(made),
        Err(refused) => HandoffOfCopilotResultResult::HandoffRefused(refused),
    };
    Ok(HandoffOfCopilotResult { result })
}

pub fn of_codex(input: HandoffOfCodexInput) -> Outcome<HandoffOfCodexResult> {
    let options = HandoffOptions {
        path: PATH,
        max_bytes: input
            .max_bytes
            .map(|bytes| usize::try_from(bytes).unwrap_or(usize::MAX)),
    };
    let thread = parse_json(&input.thread);
    let held = parse_json(&input.turns);
    let turns = match held {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    let rollout = codex_rollout(&input.rollout);
    let result = match handoff_of_codex(thread.as_ref(), &turns, rollout, &options) {
        Ok(made) => HandoffOfCodexResultResult::HandoffMade(made),
        Err(refused) => HandoffOfCodexResultResult::HandoffRefused(refused),
    };
    Ok(HandoffOfCodexResult { result })
}

pub fn codex_seed(input: HandoffCodexSeedInput) -> Outcome<HandoffCodexSeedResult> {
    let seed = make_codex_seed(&input.handoff);
    Ok(HandoffCodexSeedResult {
        name: seed.name,
        items: canonical_json(&Value::Array(seed.items)),
    })
}

pub fn claude_seed(input: HandoffClaudeSeedInput) -> Outcome<HandoffClaudeSeedResult> {
    let ids = CountedIds::new(input.id_prefix);
    let clock = SteppedClock::new(input.now_ms, 0);
    let options = ClaudeSeedOptions {
        ids: &ids,
        clock: &clock,
        folder: &input.folder,
    };
    let made = make_claude_seed(&input.handoff, &options);
    Ok(HandoffClaudeSeedResult {
        session_id: made.session_id,
        text: made.text,
    })
}

pub fn claude_place(input: HandoffClaudePlaceInput) -> Outcome<HandoffClaudePlaceResult> {
    Ok(HandoffClaudePlaceResult {
        place: claude_session_place(&input.folder, &input.session_id),
    })
}

pub fn copilot_seed(input: HandoffCopilotSeedInput) -> Outcome<HandoffCopilotSeedResult> {
    let ids = CountedIds::new(input.id_prefix);
    let clock = SteppedClock::new(input.now_ms, 0);
    let options = CopilotSeedOptions {
        ids: &ids,
        clock: &clock,
    };
    Ok(HandoffCopilotSeedResult {
        text: make_copilot_seed(&input.handoff, &options),
    })
}

pub fn there_and_back(input: HandoffThereAndBackInput) -> Outcome<HandoffThereAndBackResult> {
    let first = moved(input.cli, &input.handoff).map_err(failed)?;
    let settled = match &first {
        Ok(made) => {
            let again = moved(input.cli, &made.handoff).map_err(failed)?;
            let mut expected = made.clone();
            let summary = expected.handoff.summary.get_or_insert_default();
            *summary = format!("{summary}\n\n{}", prompts::handoff_source(PATH));
            again == Ok(expected)
        }
        Err(_) => false,
    };
    let result = match first {
        Ok(made) => HandoffThereAndBackResultResult::HandoffMade(made),
        Err(refused) => HandoffThereAndBackResultResult::HandoffRefused(refused),
    };
    Ok(HandoffThereAndBackResult { result, settled })
}

pub fn text(input: HandoffTextInput) -> Outcome<HandoffTextResult> {
    Ok(HandoffTextResult {
        text: handoff_text(&input.handoff),
    })
}

pub fn open_code_seed(input: HandoffOpenCodeSeedInput) -> Outcome<HandoffOpenCodeSeedResult> {
    let ids = CountedIds::new(input.id_prefix);
    let clock = SteppedClock::new(input.now_ms, 0);
    let model = input.model.map(|held| OpenCodeModel {
        provider_id: held.provider_id,
        id: held.id,
    });
    let options = OpenCodeSeedOptions {
        ids: &ids,
        clock: &clock,
        folder: &input.folder,
        model: model.as_ref(),
        agent: input.agent.as_deref(),
    };
    Ok(HandoffOpenCodeSeedResult {
        text: seed::open_code_seed(&input.handoff, &options),
    })
}
