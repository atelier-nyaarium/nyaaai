//! Codec cases.

use nyaaai_agentic::codec::{Codec, Mode};
use nyaaai_agentic::dialects::local::{LocalDialect, LocalReplay, local_chat};
use nyaaai_agentic::dialects::opencode::opencode_chat;
use nyaaai_agentic::dialects::openrouter::open_router_chat;
use nyaaai_agentic::gemini::codec::gemini_codec;
use nyaaai_agentic::hosts::opencode::{OpenCodeHost, opencode_host};
use nyaaai_agentic::messages::codec::messages_codec;
use nyaaai_agentic::responses::codec::responses_codec;
use nyaaai_agentic::step::StepAssembler;
use nyaaai_contract::json::{Object, Value, canonical_json};
use nyaaai_contract::shapes::step::Failure;
use nyaaai_contract::time::SteppedClock;
use nyaaai_testkit::cases::Outcome;

use super::shapes::*;

type Built = Box<dyn Codec>;

fn local_of(name: &CodecName) -> Outcome<Built> {
    let Some(local) = &name.local else {
        return Err("a local codec needs its `local` part".to_owned());
    };
    if let Some(path) = &local.chat_path
        && !path.starts_with('/')
    {
        return Err(format!("a chat path starts with a slash: {path}"));
    }
    let dialect = LocalDialect {
        label: local.label.clone(),
        replay: local.replay.map(|replay| match replay {
            LocalNameReplay::Reasoning => LocalReplay::Reasoning,
            LocalNameReplay::ReasoningContent => LocalReplay::ReasoningContent,
        }),
        chat_path: local.chat_path.clone(),
        optional_key: local.optional_key == Some(true),
    };
    Ok(Box::new(local_chat(
        name.facts.as_ref(),
        &local.host,
        dialect,
    )))
}

fn host_of(name: &CodecName) -> Outcome<OpenCodeHost<SteppedClock>> {
    let Some(prefix) = &name.prefix else {
        return Err("a native codec needs its `prefix`".to_owned());
    };
    Ok(opencode_host(
        prefix,
        SteppedClock::new(name.now_ms.unwrap_or(0), 0),
    ))
}

/// A later family adds one arm here, and one row in `codecOf.ts`.
pub(super) fn codec_of(name: &CodecName) -> Outcome<Built> {
    let key = format!("{}/{}", name.family.as_str(), name.dialect);
    match key.as_str() {
        "chat-completions/openrouter" => {
            let facts = name.facts.as_ref();
            Ok(Box::new(open_router_chat(
                facts.is_none_or(|facts| facts.api.structured),
            )))
        }
        "chat-completions/opencode" => Ok(Box::new(opencode_chat(
            name.facts.as_ref(),
            SteppedClock::new(name.now_ms.unwrap_or(0), 0),
        ))),
        "chat-completions/local" => local_of(name),
        "responses/opencode" => Ok(Box::new(responses_codec(
            host_of(name)?,
            name.facts.as_ref(),
        ))),
        "messages/opencode" => Ok(Box::new(messages_codec(
            host_of(name)?,
            name.facts.as_ref(),
        ))),
        "generate-content/opencode" => {
            Ok(Box::new(gemini_codec(host_of(name)?, name.facts.as_ref())))
        }
        _ => Err(format!("no codec named {key}")),
    }
}

pub fn encode(input: CodecEncodeInput) -> Outcome<CodecEncodeResult> {
    let mode = match input.mode {
        CodecEncodeInputMode::Stream => Mode::Stream,
        CodecEncodeInputMode::Complete => Mode::Complete,
    };
    Ok(match codec_of(&input.codec)?.encode(&input.request, mode) {
        Ok(encoded) => CodecEncodeResult {
            encoded: Some(encoded),
            refusal: None,
        },
        Err(refusal) => CodecEncodeResult {
            encoded: None,
            refusal: Some(refusal),
        },
    })
}

/// Cache marks may shift on append.
fn unmarked(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(unmarked).collect()),
        Value::Object(object) => {
            let mut out = Object::new();
            for (key, held) in object.iter().filter(|(key, _)| *key != "cache_control") {
                out.insert(key, unmarked(held));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

fn wire_history(body: &Value) -> Vec<Value> {
    match ["messages", "input", "contents"]
        .iter()
        .find_map(|key| body.get(key))
    {
        Some(Value::Array(items)) => items.iter().map(unmarked).collect(),
        _ => Vec::new(),
    }
}

/// The last item may gain trailing blocks.
fn kept(before: &Value, after: Option<&Value>, last: bool) -> bool {
    let Some(after) = after else {
        return false;
    };
    let (true, Value::Object(was), Value::Object(now)) = (last, before, after) else {
        return canonical_json(before) == canonical_json(after);
    };
    let mut cut = Object::new();
    for (key, held) in now.iter() {
        let value = match (held, was.get(key)) {
            (Value::Array(items), Some(Value::Array(prior))) => {
                Value::Array(items.iter().take(prior.len()).cloned().collect())
            }
            _ => held.clone(),
        };
        cut.insert(key, value);
    }
    canonical_json(before) == canonical_json(&Value::Object(cut))
}

pub fn appended(input: CodecAppendedInput) -> Outcome<CodecAppendedResult> {
    let codec = codec_of(&input.codec)?;
    let mut longer = input.request.clone();
    longer.history.extend(input.appended.iter().cloned());
    let before = wire_history(&codec.encode(&input.request, Mode::Complete)?.body);
    let after = wire_history(&codec.encode(&longer, Mode::Complete)?.body);
    let last = before.len().saturating_sub(1);
    let changed = before
        .iter()
        .enumerate()
        .filter(|(at, item)| !kept(item, after.get(*at), *at == last))
        .map(|(at, _)| at as i64)
        .collect();
    Ok(CodecAppendedResult { changed })
}

pub fn stream(input: CodecStreamInput) -> Outcome<CodecStreamResult> {
    let codec = codec_of(&input.codec)?;
    let mut decoder = codec.stream();
    let mut assembler = StepAssembler::new();
    let mut events = Vec::new();
    let mut failure: Option<Failure> = None;
    let mut fed = |pushed: Vec<_>| {
        for event in pushed {
            events.push(event);
            let held = events.last().map(|event| assembler.add(event));
            if let Some(Err(error)) = held {
                return Some(*error.failure);
            }
        }
        None
    };
    for item in &input.items {
        let mut pushed = Vec::new();
        let outcome = decoder.push(item, &mut pushed);
        failure = fed(pushed).or(outcome.err().map(|error| *error.failure));
        if failure.is_some() {
            break;
        }
    }
    if failure.is_none() {
        let mut pushed = Vec::new();
        let outcome = decoder.end(&mut pushed);
        failure = fed(pushed).or(outcome.err().map(|error| *error.failure));
    }
    let result = failure.is_none().then(|| assembler.result());
    Ok(CodecStreamResult {
        events,
        result,
        failure,
    })
}

pub fn complete(input: CodecCompleteInput) -> Outcome<CodecCompleteResult> {
    Ok(match codec_of(&input.codec)?.complete(&input.body) {
        Ok(result) => CodecCompleteResult {
            result: Some(result),
            failure: None,
        },
        Err(error) => CodecCompleteResult {
            result: None,
            failure: Some(*error.failure),
        },
    })
}

pub fn failure(input: CodecFailureInput) -> Outcome<CodecFailureResult> {
    Ok(CodecFailureResult {
        failure: codec_of(&input.codec)?.failure(input.status, &input.body, &input.headers),
    })
}
