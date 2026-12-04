//! Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/// prompts/agentic/answer-correction.md
pub fn answer_correction(issues: &str) -> String {
    [
        "The answer does not match its schema:\u{a}",
        issues,
        "\u{a}\u{a}Send the whole corrected answer.",
    ]
    .concat()
}

/// prompts/agentic/answer-not-json.md
pub const ANSWER_NOT_JSON: &str = "The answer is not valid JSON.";

/// prompts/agentic/history-summary.md
pub fn history_summary(summary: &str) -> String {
    ["# Summary of Older History\u{a}\u{a}", summary, ""].concat()
}

/// prompts/agentic/invalid-input-fix.md
pub fn invalid_input_fix(name: &str) -> String {
    ["Match the input schema of ", name, "."].concat()
}

/// prompts/agentic/malformed-input-fix.md
pub const MALFORMED_INPUT_FIX: &str =
    "Send the arguments as one JSON object matching the input schema.";

/// prompts/agentic/malformed-input.md
pub fn malformed_input(name: &str) -> String {
    ["The arguments for ", name, " are not valid JSON."].concat()
}

/// prompts/agentic/not-run.md
pub const NOT_RUN: &str = "Not run: the run ended to ask first.";

/// prompts/agentic/parked-result.md
pub const PARKED_RESULT: &str = "The run ended here to ask. The next message answers.";

/// prompts/agentic/prompt-section.md
pub fn prompt_section(title: &str, body: &str) -> String {
    ["# ", title, "\u{a}\u{a}", body, ""].concat()
}

/// prompts/agentic/refusal-text.md
pub fn refusal_text(message: &str, fix: &str) -> String {
    ["", message, " ", fix, ""].concat()
}

/// prompts/agentic/result-elided.md
pub const RESULT_ELIDED: &str =
    "[Result elided to fit the context budget. Call the tool again if you need it.]";

/// prompts/agentic/result-unknown.md
pub const RESULT_UNKNOWN: &str = "Result unknown: the run stopped before this call finished.";

/// prompts/agentic/state-note.md
pub fn state_note(state: &str) -> String {
    ["<system-reminder>\u{a}", state, "\u{a}</system-reminder>"].concat()
}

/// prompts/agentic/system-prose.md
pub const SYSTEM_PROSE: &str = "# Response Prose\u{a}\u{a}- Short replies. Lead with the answer or outcome.\u{a}- Between tool calls, write no text.\u{a}- Write text only to ask the owner something, or as the final reply.\u{a}- No filler or closing offers.\u{a}- Name files and symbols as the tools report them.\u{a}- Regular quotes, never smart quotes.";

/// prompts/agentic/system-tools.md
pub const SYSTEM_TOOLS: &str = "# Tool Use\u{a}\u{a}**No Dummy Parameters:** Never invent parameters, especially ids and paths. Read them from tool results first.\u{a}\u{a}**Fix and Run:** A refused or failed call returns `message` and `fix`. Follow `fix`, then call again.\u{a}\u{a}**Error Handling:** When a fix needs the owner, stop and ask. Never repeat a refused call unchanged.";

/// prompts/agentic/unknown-tool-fix.md
pub const UNKNOWN_TOOL_FIX: &str = "Use a tool from the tool list.";

/// prompts/agentic/unknown-tool.md
pub fn unknown_tool(name: &str) -> String {
    ["No tool named ", name, "."].concat()
}
