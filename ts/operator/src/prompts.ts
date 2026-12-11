// Generated from prompts/operator by scripts/contract.ts. Do not edit.

/** prompts/operator/cleared-note.md */
export const clearedNote = (slots: { rows: string; sourcePath: string }): string =>
	`[The owner cleared ${slots.rows} earlier rows of this conversation without summarizing them. They remain in the transcript at: ${slots.sourcePath}]`;

/** prompts/operator/compacted-summary.md */
export const compactedSummary = (slots: { summary: string; sourcePath: string }): string =>
	`This session is being continued from an earlier part of this conversation, which the owner compacted above a message they chose. The summary below covers everything before that message.

${slots.summary}

If you need specific details from before the compaction, read the full transcript at: ${slots.sourcePath}

The messages after this summary are the conversation from that message on, kept verbatim.`;

/** prompts/operator/summary-ask.md */
export const summaryAsk =
	'Summarize this conversation for the model that continues it. Your summary takes the place of everything above, so anything you leave out is lost.\n\nUse these sections in this order. Write "None" under an empty one.\n\n## Goal\nWhat the person wants overall, in their words where possible.\n\n## Instructions\nRules, preferences and choices the person stated about how to work. Quote them.\n\n## Decisions\nEach choice made and why. Include what was ruled out.\n\n## Files and artifacts\nEvery file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.\n\n## Current state\nWhat is done and verified, and what is done but not yet verified. Say which.\n\n## Next steps\nWhat was about to be done, in order.\n\nCopy exact strings exactly: paths, identifiers, commands, error messages, numbers. Terse bullets. Answer with the summary alone, and leave this request out of it. Call no tools.';

/** prompts/operator/summary-stands.md */
export const summaryStands = (slots: { summary: string }): string =>
	`The earlier part of this conversation was compacted. This summary stands for it. The messages after it are kept as they were.

${slots.summary}`;
