// Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/** prompts/agentic/answer-correction.md */
export const answerCorrection = (slots: { issues: string }): string =>
	`The answer does not match its schema:
${slots.issues}

Send the whole corrected answer.`;

/** prompts/agentic/answer-not-json.md */
export const answerNotJson = "The answer is not valid JSON.";

/** prompts/agentic/cancelled-fix.md */
export const cancelledFix = "End your turn.";

/** prompts/agentic/cancelled.md */
export const cancelled = (slots: { name: string }): string => `${slots.name} was cancelled.`;

/** prompts/agentic/crashed-fix.md */
export const crashedFix = "Check the current state, then retry.";

/** prompts/agentic/crashed.md */
export const crashed = (slots: { name: string; message: string }): string => `${slots.name} failed: ${slots.message}`;

/** prompts/agentic/drift-changed.md */
export const driftChanged = (slots: { count: string }): string => `${slots.count} changed`;

/** prompts/agentic/drift-new.md */
export const driftNew = (slots: { count: string }): string => `${slots.count} new`;

/** prompts/agentic/drift-removed.md */
export const driftRemoved = (slots: { count: string }): string => `${slots.count} removed`;

/** prompts/agentic/history-summary.md */
export const historySummary = (slots: { summary: string }): string =>
	`# Summary of Older History

${slots.summary}`;

/** prompts/agentic/host-failed-fix.md */
export const hostFailedFix = "End your turn and report it.";

/** prompts/agentic/host-failed.md */
export const hostFailed = (slots: { name: string; message: string }): string =>
	`${slots.name} could not run: ${slots.message}`;

/** prompts/agentic/input-too-large-fix.md */
export const inputTooLargeFix = "Send less per call, or split the input across calls.";

/** prompts/agentic/input-too-large.md */
export const inputTooLarge = (slots: { name: string; limit: string }): string =>
	`The arguments for ${slots.name} are over the ${slots.limit}-byte limit.`;

/** prompts/agentic/invalid-input-fix.md */
export const invalidInputFix = (slots: { name: string }): string => `Match the input schema of ${slots.name}.`;

/** prompts/agentic/invalid-output-fix.md */
export const invalidOutputFix = "Do not rely on this tool's result; report it as a bug.";

/** prompts/agentic/invalid-output.md */
export const invalidOutput = (slots: { name: string }): string => `${slots.name} produced output outside its schema.`;

/** prompts/agentic/malformed-input-fix.md */
export const malformedInputFix = "Send the arguments as one JSON object matching the input schema.";

/** prompts/agentic/malformed-input.md */
export const malformedInput = (slots: { name: string }): string =>
	`The arguments for ${slots.name} are not valid JSON.`;

/** prompts/agentic/mark-changed.md */
export const markChanged = "changed";

/** prompts/agentic/mark-new.md */
export const markNew = "new";

/** prompts/agentic/next-after-end.md */
export const nextAfterEnd = "next was called after its wrapper ended.";

/** prompts/agentic/no-scripted-answer.md */
export const noScriptedAnswer = (slots: { name: string }): string => `No answer is scripted for ${slots.name}.`;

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
export const refusalText = (slots: { message: string; fix: string }): string => `${slots.message} Fix: ${slots.fix}`;

/** prompts/agentic/reload-current.md */
export const reloadCurrent = "The tool list is current.";

/** prompts/agentic/reload-done.md */
export const reloadDone = "The next step lists the tools as they are now.";

/** prompts/agentic/reload-tools.md */
export const reloadTools =
	"# Reload Tools\n\nSwap your tool list for the current one. After it, new and changed tools can be called.\n\nThe next step re-reads the whole conversation uncached. Call it only when you need a new or changed tool. Does nothing when your list is current.";

/** prompts/agentic/result-cut.md */
export const resultCut = (slots: { shown: string; total: string }): string =>
	`[cut: ${slots.shown} of ${slots.total} characters shown. Ask for a smaller part.]`;

/** prompts/agentic/result-elided.md */
export const resultElided = "[Result elided to fit the context budget. Call the tool again if you need it.]";

/** prompts/agentic/result-unknown.md */
export const resultUnknown = "Result unknown: the run stopped before this call finished.";

/** prompts/agentic/search-full.md */
export const searchFull = (slots: { title: string; description: string; schema: string }): string =>
	`${slots.title}

${slots.description}

Input schema: ${slots.schema}`;

/** prompts/agentic/search-line.md */
export const searchLine = (slots: { title: string; summary: string }): string => `${slots.title}: ${slots.summary}`;

/** prompts/agentic/search-marked.md */
export const searchMarked = (slots: { name: string; mark: string }): string => `${slots.name} (${slots.mark})`;

/** prompts/agentic/search-names.md */
export const searchNames = "Tool names to show in full.";

/** prompts/agentic/search-reload-hint.md */
export const searchReloadHint = (slots: { reload: string }): string =>
	`New and changed tools can be called after ${slots.reload}.`;

/** prompts/agentic/search-removed.md */
export const searchRemoved = (slots: { names: string }): string => `Removed: ${slots.names}`;

/** prompts/agentic/search-tools.md */
export const searchTools =
	"# Search Tools\n\nYour tool list can fall behind: tools get added, changed or removed while you work. This shows the current ones.\n\n- Call it with nothing: every current tool, one line each. New and changed ones are marked.\n- Call it with `names`: the full description and input schema of those tools.\n\nA new or changed tool can be called after `reload_tools`.";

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

/** prompts/agentic/tool-added.md */
export const toolAdded = (slots: { name: string }): string => `${slots.name} was added since the tools were listed.`;

/** prompts/agentic/tool-changed.md */
export const toolChanged = (slots: { name: string }): string => `${slots.name} changed since it was listed.`;

/** prompts/agentic/tool-removed.md */
export const toolRemoved = (slots: { name: string }): string => `${slots.name} was removed since it was listed.`;

/** prompts/agentic/tool-stale-fix.md */
export const toolStaleFix = (slots: { reload: string }): string =>
	`Call ${slots.reload} to list the tools as they are now.`;

/** prompts/agentic/tool-stale-no-reload-fix.md */
export const toolStaleNoReloadFix = "Ask the person to reload the tool list.";

/** prompts/agentic/tools-changed.md */
export const toolsChanged = (slots: { counts: string }): string =>
	`Tools changed since they were listed: ${slots.counts}.`;

/** prompts/agentic/unknown-tool-fix.md */
export const unknownToolFix = "Use a tool from the tool list.";

/** prompts/agentic/unknown-tool.md */
export const unknownTool = (slots: { name: string }): string => `No tool named ${slots.name}.`;

/** prompts/agentic/written-before.md */
export const writtenBefore = (slots: { files: string }): string => `Written before the failure: ${slots.files}.`;
