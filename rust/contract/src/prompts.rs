//! Generated from prompts/contract by scripts/contract.ts. Do not edit.

/// prompts/contract/handoff-assistant.md
pub fn handoff_assistant(text: &str) -> String {
    ["## Assistant\u{a}\u{a}", text, ""].concat()
}

/// prompts/contract/handoff-call.md
pub fn handoff_call(call: &str) -> String {
    ["Called ", call, ""].concat()
}

/// prompts/contract/handoff-end.md
pub const HANDOFF_END: &str = "## End of the record";

/// prompts/contract/handoff-files.md
pub fn handoff_files(files: &str) -> String {
    ["Files its edit tools changed. Changes made by shell commands or sub-agents are not listed.\u{a}", files, ""].concat()
}

/// prompts/contract/handoff-finished.md
pub const HANDOFF_FINISHED: &str = "The last turn finished.";

/// prompts/contract/handoff-frame.md
pub fn handoff_frame(cli: &str) -> String {
    ["What follows is a record of an earlier conversation in another tool, ", cli, ". The tools it names may not exist here. The oldest tool inputs and results may be left out for size."].concat()
}

/// prompts/contract/handoff-left-out.md
pub fn handoff_left_out(kind: &str) -> String {
    ["[", kind, " left out]"].concat()
}

/// prompts/contract/handoff-left.md
pub fn handoff_left(left: &str) -> String {
    ["Oldest entries left out for size: ", left, "."].concat()
}

/// prompts/contract/handoff-open-call.md
pub fn handoff_open_call(call: &str) -> String {
    ["Called ", call, "\u{a}The call did not complete."].concat()
}

/// prompts/contract/handoff-open-result.md
pub const HANDOFF_OPEN_RESULT: &str = "The call did not complete.";

/// prompts/contract/handoff-origin.md
pub fn handoff_origin(origin: &str, text: &str) -> String {
    ["From ", origin, ":\u{a}", text, ""].concat()
}

/// prompts/contract/handoff-ready.md
pub const HANDOFF_READY: &str = "I have the record of the earlier conversation.";

/// prompts/contract/handoff-source.md
pub fn handoff_source(path: &str) -> String {
    ["The original transcript: ", path, ""].concat()
}

/// prompts/contract/handoff-summary.md
pub fn handoff_summary(summary: &str) -> String {
    ["## Summary\u{a}\u{a}", summary, ""].concat()
}

/// prompts/contract/handoff-title.md
pub fn handoff_title(cli: &str) -> String {
    ["Continued from ", cli, ""].concat()
}

/// prompts/contract/handoff-unfinished.md
pub const HANDOFF_UNFINISHED: &str = "The last turn stopped before it finished.";

/// prompts/contract/handoff-user.md
pub fn handoff_user(text: &str) -> String {
    ["## User\u{a}\u{a}", text, ""].concat()
}
