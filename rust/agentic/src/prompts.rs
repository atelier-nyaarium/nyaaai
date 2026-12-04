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

/// prompts/agentic/not-restored.md
pub fn not_restored(reads: &str) -> String {
    ["Not restored: ", reads, ""].concat()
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

/// prompts/agentic/summary-input.md
pub fn summary_input(summary: &str, turns: &str, candidates: &str) -> String {
    [
        "<current_summary>\u{a}",
        summary,
        "\u{a}</current_summary>\u{a}\u{a}<removed_turns>\u{a}",
        turns,
        "\u{a}</removed_turns>\u{a}\u{a}<restore_candidates>\u{a}",
        candidates,
        "\u{a}</restore_candidates>",
    ]
    .concat()
}

/// prompts/agentic/summary-restore.md
pub const SUMMARY_RESTORE: &str = "In `restore`, name the reads the agent needs to carry on with Next steps, by their number in the restore candidates, most important first. Take the narrowest read that is enough. Include every file named in Next steps or Open problems. Leave out anything the summary already holds in full.";

/// prompts/agentic/summary-system.md
pub fn summary_system(budget: &str) -> String {
    ["You keep the working memory of an agent. Its older turns are being removed from its context, and it continues from your summary alone. Anything you leave out is lost.\u{a}\u{a}You get the current summary, if there is one, and the turns being removed. Answer with the complete updated summary.\u{a}\u{a}Use these sections in this order. Write \"None\" under an empty one.\u{a}\u{a}## Goal\u{a}What the user wants overall, in their words where possible. Carry it forward unchanged unless the user changed it.\u{a}\u{a}## User instructions\u{a}Rules, preferences and choices the user stated about how to work. Quote them.\u{a}\u{a}## Procedures\u{a}How the work is done here: what the agent would otherwise have to find out again. The exact command that works. How a tool is driven, step by step. The order the person agreed to. What was tried and failed, and what to do instead.\u{a}Copy every procedure in the current summary that still holds, word for word. Add one for each thing the next steps need that the agent learned in the removed turns. Remove one only when a later turn replaced it.\u{a}\u{a}## Decisions\u{a}Each choice made and why. Include what was ruled out, so it is not tried again.\u{a}\u{a}## Files and artifacts\u{a}Every file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.\u{a}\u{a}## Current state\u{a}What is done and verified, and what is done but not yet verified. Say which.\u{a}\u{a}## Open problems\u{a}Unresolved errors with the exact message, and questions waiting on the user.\u{a}\u{a}## Next steps\u{a}What the agent was about to do, in order.\u{a}\u{a}Rules:\u{a}- Merge into the current summary. Keep every item that is still true. Update an item when the turns change it. Mark finished work done in a few words rather than deleting it.\u{a}- Remove an item only when a later turn supersedes it, or when it is content the agent can get back by reading a file or running a command again. Then keep the path or command.\u{a}- Copy exact strings exactly: paths, identifiers, commands, error messages, numbers, versions.\u{a}- Write only what the turns show. Do not assume the outcome of anything not seen.\u{a}- Terse bullets. No narrative, no turn-by-turn retelling.\u{a}- Stay under ", budget, " characters. If you must cut, shorten Files and artifacts first, then Current state, then Decisions. Never cut Goal, User instructions or Procedures."].concat()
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
