//! Handoff cases.

use nyaaai_contract::id::CountedIds;
use nyaaai_contract::time::SteppedClock;
use nyaaai_operator::claude::handoff::{ClaudeHandoffOptions, handoff_of_claude};
use nyaaai_operator::handoff::handoff_text;
use nyaaai_operator::opencode::seed;
use nyaaai_operator::opencode::seed::{OpenCodeModel, OpenCodeSeedOptions};
use nyaaai_testkit::cases::{Outcome, failed};

use super::shapes::*;

fn whole(text: &str) -> String {
    text.to_owned()
}

fn after_first_line(text: &str) -> String {
    text.split_once('\n')
        .map_or(text, |(_, rest)| rest)
        .to_owned()
}

pub fn of_claude(input: HandoffOfClaudeInput) -> Outcome<HandoffOfClaudeResult> {
    let whole_body: &dyn Fn(&str) -> String = &whole;
    let after_body: &dyn Fn(&str) -> String = &after_first_line;
    let body_of = match input.body_of {
        None => None,
        Some(BodyOf::Whole) => Some(whole_body),
        Some(BodyOf::AfterFirstLine) => Some(after_body),
    };
    let secrets = input.secrets.unwrap_or_default();
    let options = ClaudeHandoffOptions {
        path: "/sessions/old.jsonl",
        secrets: &secrets,
        body_of,
        max_bytes: input.max_bytes.map(|bytes| bytes as usize),
    };
    let lines = input.lines.into_iter().map(Ok::<String, std::io::Error>);
    let result = match handoff_of_claude(lines, &options).map_err(failed)? {
        Ok(made) => HandoffOfClaudeResultResult::HandoffMade(made),
        Err(refused) => HandoffOfClaudeResultResult::HandoffRefused(refused),
    };
    Ok(HandoffOfClaudeResult { result })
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
