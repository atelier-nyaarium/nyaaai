//! A run's final answer, held to its schema.

use nyaaai_contract::json::{Value, parse_json};
use nyaaai_contract::shapes::conversation::AnswerSpec;
use nyaaai_contract::shapes::step::CanonicalRequestSchema;
use nyaaai_contract::strict_schema::{normalize_schema, schema_problems, validate};
use nyaaai_contract::text::trim_text;

use crate::prompts::ANSWER_NOT_JSON;
use crate::schema_projection::without_nulls;
use crate::tools::render::issue_lines;

/// The schema a request sends for an answer.
pub fn answer_schema(spec: Option<&AnswerSpec>) -> Option<CanonicalRequestSchema> {
    spec.map(|spec| CanonicalRequestSchema {
        name: spec.name.clone(),
        json: spec.schema.clone(),
    })
}

/// The text inside one fenced block around the whole answer, or the text.
pub fn unfenced(text: &str) -> &str {
    let trimmed = trim_text(text);
    trimmed
        .strip_prefix("```")
        .and_then(|held| held.split_once('\n'))
        .and_then(|(_, inner)| inner.strip_suffix("```"))
        .unwrap_or(trimmed)
}

/// Why the schema cannot be held to: what the validator does not check.
pub fn answer_problems(spec: &AnswerSpec) -> Vec<String> {
    let schema = normalize_schema(&Value::Object(spec.schema.clone()));
    issue_lines(&schema_problems(&schema))
}

/// The answer, or each issue with it.
pub fn checked_answer(spec: &AnswerSpec, text: &str) -> Result<Value, Vec<String>> {
    let Some(parsed) = parse_json(unfenced(text)) else {
        return Err(vec![ANSWER_NOT_JSON.to_owned()]);
    };
    let schema = normalize_schema(&Value::Object(spec.schema.clone()));
    let answer = without_nulls(&schema, &parsed);
    let issues = validate(&schema, &answer);
    if issues.is_empty() {
        Ok(answer)
    } else {
        Err(issue_lines(&issues))
    }
}
