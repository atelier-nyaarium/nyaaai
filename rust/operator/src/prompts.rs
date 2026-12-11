//! Generated from prompts/operator by scripts/contract.ts. Do not edit.

/// prompts/operator/cleared-note.md
pub fn cleared_note(rows: &str, source_path: &str) -> String {
    ["[The owner cleared ", rows, " earlier rows of this conversation without summarizing them. They remain in the transcript at: ", source_path, "]"].concat()
}

/// prompts/operator/compacted-summary.md
pub fn compacted_summary(summary: &str, source_path: &str) -> String {
    ["This session is being continued from an earlier part of this conversation, which the owner compacted above a message they chose. The summary below covers everything before that message.\u{a}\u{a}", summary, "\u{a}\u{a}If you need specific details from before the compaction, read the full transcript at: ", source_path, "\u{a}\u{a}The messages after this summary are the conversation from that message on, kept verbatim."].concat()
}

/// prompts/operator/summary-ask.md
pub const SUMMARY_ASK: &str = "Summarize this conversation for the model that continues it. Your summary takes the place of everything above, so anything you leave out is lost.\u{a}\u{a}Use these sections in this order. Write \"None\" under an empty one.\u{a}\u{a}## Goal\u{a}What the person wants overall, in their words where possible.\u{a}\u{a}## Instructions\u{a}Rules, preferences and choices the person stated about how to work. Quote them.\u{a}\u{a}## Decisions\u{a}Each choice made and why. Include what was ruled out.\u{a}\u{a}## Files and artifacts\u{a}Every file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.\u{a}\u{a}## Current state\u{a}What is done and verified, and what is done but not yet verified. Say which.\u{a}\u{a}## Next steps\u{a}What was about to be done, in order.\u{a}\u{a}Copy exact strings exactly: paths, identifiers, commands, error messages, numbers. Terse bullets. Answer with the summary alone, and leave this request out of it. Call no tools.";

/// prompts/operator/summary-stands.md
pub fn summary_stands(summary: &str) -> String {
    ["The earlier part of this conversation was compacted. This summary stands for it. The messages after it are kept as they were.\u{a}\u{a}", summary, ""].concat()
}
