//! How much of a model's window a request may fill, and whether one fits.

use nyaaai_contract::json::{Object, Value, stringify_json};
use nyaaai_contract::shape::Shape;
use nyaaai_contract::shapes::model::{ModelView, ModelViewPrice, PriceTier};
use nyaaai_contract::shapes::step::{ToolSpec, Turn, TurnPart};
use nyaaai_contract::text::text_length;

use crate::models::view::usable_limit;

////////////////////////////////
//  Interfaces & Types

/// What sizing reads of a view.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SizedView {
    pub prompt_limit: Option<f64>,
    /// None when the view's limit is unusable.
    pub output_limit: Option<f64>,
    /// The price's tiers; none when the price is free, unknown or absent.
    pub tiers: Option<Vec<PriceTier>>,
}

impl From<&ModelView> for SizedView {
    fn from(view: &ModelView) -> Self {
        Self {
            prompt_limit: view.prompt_limit,
            output_limit: view
                .output_limit
                .and_then(usable_limit)
                .map(|limit| limit as f64),
            tiers: match &view.price {
                Some(ModelViewPrice::Price(price)) => Some(price.tiers.clone()),
                _ => None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    /// The reply's reserve. A request sends it as `max_tokens`.
    pub output_tokens: f64,
    /// What a request may hold.
    pub prompt_tokens: f64,
    /// `prompt_tokens`, stopped below the first priced tier.
    pub target_tokens: f64,
}

/// A request's size, read once for every route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measured {
    pub chars: usize,
    pub tokens: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Budget {
    /// History past this rotates.
    pub pool_tokens: f64,
    /// What a rotation keeps.
    pub keep_tokens: f64,
    pub summary_tokens: f64,
    pub restore_tokens: Option<f64>,
}

/// Every part of a request its size counts.
#[derive(Debug, Clone, Copy)]
pub struct PromptParts<'a> {
    pub system: &'a [String],
    pub summary: Option<&'a str>,
    pub history: &'a [Turn],
    pub state: Option<&'a str>,
    pub tools: Option<&'a [ToolSpec]>,
    pub schema: Option<&'a Object>,
}

////////////////////////////////
//  Constants

const DEFAULT_CHARS_PER_TOKEN: f64 = 4.0;
const DEFAULT_WINDOW_TOKENS: f64 = 128_000.0;
/// Rules and tools.
const FIXED_TOKENS: f64 = 32_000.0;
/// Reply and summary output.
const OUTPUT_TOKENS: f64 = 32_000.0;
const LARGE_OUTPUT_TOKENS: f64 = 64_000.0;
const LARGE_WINDOW_TOKENS: f64 = 900_000.0;
/// Caps each reserve on a small window.
const RESERVE_SHARE: f64 = 0.25;
const SUMMARY_SHARE: f64 = 0.1;
const RESTORE_SHARE: f64 = 0.1;
const KEEP_SHARE: f64 = 0.1;
/// Floating reminders per request.
const FLOATING_TOKENS: f64 = 1000.0;
const FLOATING_SHARE: f64 = 0.05;
/// A refused request weighs this share of its window.
const REFUSED_SHARE: f64 = 1.1;
/// Most characters a room steps down to undo rounding.
const ROUNDING_STEPS: usize = 3;

////////////////////////////////
//  Functions & Helpers

fn window_tokens_of(view: Option<&SizedView>) -> f64 {
    view.and_then(|view| view.prompt_limit)
        .unwrap_or(DEFAULT_WINDOW_TOKENS)
}

fn reserved(tokens: f64, window_tokens: f64) -> f64 {
    tokens.min((window_tokens * RESERVE_SHARE).floor())
}

/// The reserve stops at what the model can write.
pub fn limit_of(view: Option<&SizedView>) -> Limit {
    let window_tokens = window_tokens_of(view);
    let output_tokens = reserved(
        if window_tokens >= LARGE_WINDOW_TOKENS {
            LARGE_OUTPUT_TOKENS
        } else {
            OUTPUT_TOKENS
        },
        window_tokens,
    )
    .min(
        view.and_then(|view| view.output_limit)
            .unwrap_or(f64::INFINITY),
    );
    let prompt_tokens = window_tokens - output_tokens;
    let tier = view
        .and_then(|view| view.tiers.as_ref())
        .and_then(|tiers| tiers.iter().find(|tier| tier.min_prompt_tokens > 0.0))
        .map_or(f64::INFINITY, |tier| tier.min_prompt_tokens);
    // A prompt of exactly a tier's first token is billed at that tier.
    Limit {
        output_tokens,
        prompt_tokens,
        target_tokens: prompt_tokens.min(tier - 1.0),
    }
}

/// What the pool leaves for rules and tools.
pub fn fixed_tokens_of(view: Option<&SizedView>) -> f64 {
    reserved(FIXED_TOKENS, window_tokens_of(view))
}

/// Floating reminders use a capped pool share.
pub fn floating_tokens_of(budget: &Budget) -> f64 {
    FLOATING_TOKENS.min((budget.pool_tokens * FLOATING_SHARE).floor())
}

pub fn budget_of(view: Option<&SizedView>) -> Budget {
    let Limit {
        target_tokens,
        output_tokens,
        ..
    } = limit_of(view);
    let pool_tokens = 0f64.max(target_tokens - fixed_tokens_of(view));
    Budget {
        pool_tokens,
        keep_tokens: (pool_tokens * KEEP_SHARE).floor(),
        summary_tokens: (pool_tokens * SUMMARY_SHARE).floor().min(output_tokens),
        restore_tokens: Some((pool_tokens * RESTORE_SHARE).floor()),
    }
}

/// The index of the candidate with the smallest pool; the first on a tie. None when there is none.
pub fn tightest(candidates: &[&SizedView]) -> Option<usize> {
    let mut least = 0;
    for (at, view) in candidates.iter().enumerate() {
        if budget_of(Some(view)).pool_tokens < budget_of(Some(candidates[least])).pool_tokens {
            least = at;
        }
    }
    (!candidates.is_empty()).then_some(least)
}

/// Wire characters of turns.
pub fn history_chars(turns: &[Turn]) -> usize {
    let mut chars = 0;
    for turn in turns {
        let step = match turn {
            Turn::User(user) => {
                chars += text_length(&user.text);
                continue;
            }
            Turn::Step(step) => step,
        };
        for part in &step.parts {
            chars += match part {
                TurnPart::Text(held) => text_length(&held.text),
                TurnPart::Call(held) => text_length(&held.name) + text_length(&held.arguments),
                TurnPart::Result(held) => text_length(&held.output),
                TurnPart::Thought(_) => text_length(&stringify_json(&part.encode())),
            };
        }
    }
    chars
}

/// A text slot adds its length.
fn prompt_chars(request: PromptParts<'_>) -> usize {
    let tools = request.tools.unwrap_or_default();
    let tools = nyaaai_contract::json::Value::Array(tools.iter().map(Shape::encode).collect());
    let schema = request.schema.map_or(0, |held| {
        text_length(&stringify_json(&Value::Object(held.clone())))
    });
    text_length(&stringify_json(&tools))
        + schema
        + request
            .system
            .iter()
            .map(|text| text_length(text))
            .sum::<usize>()
        + request.summary.map_or(0, text_length)
        + request.state.map_or(0, text_length)
        + history_chars(request.history)
}

////////////////////////////////
//  Classes

/// The one judge of whether a request fits a route. Its rate is characters per prompt token, from the last request a provider billed. A clone learns apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequestSizer {
    chars_per_token: f64,
}

impl Default for RequestSizer {
    fn default() -> Self {
        Self {
            chars_per_token: DEFAULT_CHARS_PER_TOKEN,
        }
    }
}

impl RequestSizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn measure(&self, parts: PromptParts<'_>) -> Measured {
        let chars = prompt_chars(parts);
        Measured {
            chars,
            tokens: self.estimate(chars as f64),
        }
    }

    /// The request leaves the window its reply reserve.
    pub fn fits(&self, view: Option<&SizedView>, measured: &Measured) -> bool {
        measured.tokens <= limit_of(view).prompt_tokens
    }

    /// The longest text one empty slot of `around` may take, below the first priced tier.
    pub fn room(&self, view: Option<&SizedView>, around: PromptParts<'_>) -> usize {
        let target = limit_of(view).target_tokens;
        let base = prompt_chars(around) as f64;
        let mut chars = self.chars_of(target) - base;
        // Rounding may pass the target by a character or two.
        for _ in 0..ROUNDING_STEPS {
            if chars <= 0.0 || self.estimate(base + chars) <= target {
                break;
            }
            chars -= 1.0;
        }
        if chars > 0.0 && self.estimate(base + chars) <= target {
            chars as usize
        } else {
            0
        }
    }

    /// Learns from a whole billed token or more.
    pub fn observe(&mut self, measured: &Measured, input_tokens: f64) {
        if measured.chars > 0 && input_tokens.is_finite() && input_tokens >= 1.0 {
            self.chars_per_token = measured.chars as f64 / input_tokens;
        }
    }

    /// A route refused the request as too long.
    pub fn refused(&mut self, measured: &Measured, view: Option<&SizedView>) {
        self.observe(measured, (window_tokens_of(view) * REFUSED_SHARE).ceil());
    }

    /// For a share of a pool. A request is judged by `fits`.
    pub fn estimate(&self, chars: f64) -> f64 {
        (chars / self.chars_per_token).ceil()
    }

    pub fn chars_of(&self, tokens: f64) -> f64 {
        (tokens * self.chars_per_token).floor()
    }
}
