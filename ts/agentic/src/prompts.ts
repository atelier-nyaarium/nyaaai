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
