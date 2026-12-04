// Generated from prompts/agentic by scripts/contract.ts. Do not edit.

/** prompts/agentic/result-elided.md */
export const resultElided = "[Result elided to fit the context budget. Call the tool again if you need it.]";

/** prompts/agentic/result-unknown.md */
export const resultUnknown = "Result unknown: the run stopped before this call finished.";

/** prompts/agentic/state-note.md */
export const stateNote = (slots: { state: string }): string =>
	`<system-reminder>
${slots.state}
</system-reminder>`;
