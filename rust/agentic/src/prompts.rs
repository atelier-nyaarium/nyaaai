//! Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/// prompts/agentic/result-elided.md
pub const RESULT_ELIDED: &str =
    "[Result elided to fit the context budget. Call the tool again if you need it.]";

/// prompts/agentic/result-unknown.md
pub const RESULT_UNKNOWN: &str = "Result unknown: the run stopped before this call finished.";

/// prompts/agentic/state-note.md
pub fn state_note(state: &str) -> String {
    ["<system-reminder>\u{a}", state, "\u{a}</system-reminder>"].concat()
}
