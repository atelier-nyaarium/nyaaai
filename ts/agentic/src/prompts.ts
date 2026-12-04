// Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/** prompts/agentic/answer-correction.md */
export const answerCorrection = (slots: { issues: string }): string =>
	`The answer does not match its schema:
${slots.issues}

Send the whole corrected answer.`;

/** prompts/agentic/answer-not-json.md */
export const answerNotJson = "The answer is not valid JSON.";

/** prompts/agentic/history-summary.md */
export const historySummary = (slots: { summary: string }): string =>
	`# Summary of Older History

${slots.summary}`;

/** prompts/agentic/invalid-input-fix.md */
export const invalidInputFix = (slots: { name: string }): string => `Match the input schema of ${slots.name}.`;

/** prompts/agentic/malformed-input-fix.md */
export const malformedInputFix = "Send the arguments as one JSON object matching the input schema.";

/** prompts/agentic/malformed-input.md */
export const malformedInput = (slots: { name: string }): string =>
	`The arguments for ${slots.name} are not valid JSON.`;

/** prompts/agentic/not-restored.md */
export const notRestored = (slots: { reads: string }): string => `Not restored: ${slots.reads}`;

/** prompts/agentic/not-run.md */
export const notRun = "Not run: the run ended to ask first.";

/** prompts/agentic/parked-result.md */
export const parkedResult = "The run ended here to ask. The next message answers.";

/** prompts/agentic/prompt-section.md */
export const promptSection = (slots: { title: string; body: string }): string =>
	`# ${slots.title}

${slots.body}`;

/** prompts/agentic/refusal-text.md */
export const refusalText = (slots: { message: string; fix: string }): string => `${slots.message} ${slots.fix}`;

/** prompts/agentic/result-elided.md */
export const resultElided = "[Result elided to fit the context budget. Call the tool again if you need it.]";

/** prompts/agentic/result-unknown.md */
export const resultUnknown = "Result unknown: the run stopped before this call finished.";

/** prompts/agentic/state-note.md */
export const stateNote = (slots: { state: string }): string =>
	`<system-reminder>
${slots.state}
</system-reminder>`;

/** prompts/agentic/summary-input.md */
export const summaryInput = (slots: { summary: string; turns: string; candidates: string }): string =>
	`<current_summary>
${slots.summary}
</current_summary>

<removed_turns>
${slots.turns}
</removed_turns>

<restore_candidates>
${slots.candidates}
</restore_candidates>`;

/** prompts/agentic/summary-restore.md */
export const summaryRestore =
	"In `restore`, name the reads the agent needs to carry on with Next steps, by their number in the restore candidates, most important first. Take the narrowest read that is enough. Include every file named in Next steps or Open problems. Leave out anything the summary already holds in full.";

/** prompts/agentic/summary-system.md */
export const summarySystem = (slots: { budget: string }): string =>
	`You keep the working memory of an agent. Its older turns are being removed from its context, and it continues from your summary alone. Anything you leave out is lost.

You get the current summary, if there is one, and the turns being removed. Answer with the complete updated summary.

Use these sections in this order. Write "None" under an empty one.

## Goal
What the user wants overall, in their words where possible. Carry it forward unchanged unless the user changed it.

## User instructions
Rules, preferences and choices the user stated about how to work. Quote them.

## Procedures
How the work is done here: what the agent would otherwise have to find out again. The exact command that works. How a tool is driven, step by step. The order the person agreed to. What was tried and failed, and what to do instead.
Copy every procedure in the current summary that still holds, word for word. Add one for each thing the next steps need that the agent learned in the removed turns. Remove one only when a later turn replaced it.

## Decisions
Each choice made and why. Include what was ruled out, so it is not tried again.

## Files and artifacts
Every file read, created, edited or deleted, by exact path, with one line on what was done or learned. Also commands, branches, commits, URLs and IDs worth reusing.

## Current state
What is done and verified, and what is done but not yet verified. Say which.

## Open problems
Unresolved errors with the exact message, and questions waiting on the user.

## Next steps
What the agent was about to do, in order.

Rules:
- Merge into the current summary. Keep every item that is still true. Update an item when the turns change it. Mark finished work done in a few words rather than deleting it.
- Remove an item only when a later turn supersedes it, or when it is content the agent can get back by reading a file or running a command again. Then keep the path or command.
- Copy exact strings exactly: paths, identifiers, commands, error messages, numbers, versions.
- Write only what the turns show. Do not assume the outcome of anything not seen.
- Terse bullets. No narrative, no turn-by-turn retelling.
- Stay under ${slots.budget} characters. If you must cut, shorten Files and artifacts first, then Current state, then Decisions. Never cut Goal, User instructions or Procedures.`;

/** prompts/agentic/system-prose.md */
export const systemProse =
	"# Response Prose\n\n- Short replies. Lead with the answer or outcome.\n- Between tool calls, write no text.\n- Write text only to ask the owner something, or as the final reply.\n- No filler or closing offers.\n- Name files and symbols as the tools report them.\n- Regular quotes, never smart quotes.";

/** prompts/agentic/system-tools.md */
export const systemTools =
	"# Tool Use\n\n**No Dummy Parameters:** Never invent parameters, especially ids and paths. Read them from tool results first.\n\n**Fix and Run:** A refused or failed call returns `message` and `fix`. Follow `fix`, then call again.\n\n**Error Handling:** When a fix needs the owner, stop and ask. Never repeat a refused call unchanged.";

/** prompts/agentic/unknown-tool-fix.md */
export const unknownToolFix = "Use a tool from the tool list.";

/** prompts/agentic/unknown-tool.md */
export const unknownTool = (slots: { name: string }): string => `No tool named ${slots.name}.`;
