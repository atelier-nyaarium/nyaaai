// GitHub Copilot CLI session import files.

import { seedTitle, seedTurns } from "@nyaaai/contract/handoff";
import type { Ids } from "@nyaaai/contract/id";
import { stringifyJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import { type Clock, isoTime } from "@nyaaai/contract/time";

////////////////////////////////
//  Interfaces & Types

export interface CopilotSeedOptions {
	ids: Ids;
	clock: Clock;
}

////////////////////////////////
//  Constants

/** Versions the import is proven on. */
export const COPILOT_SEED_VERSIONS: readonly string[] = ["1.0.117", "1.0.124"];

const TOOL_NAME_MAX = 128;

////////////////////////////////
//  Functions & Helpers

const isNameChar = (char: string): boolean =>
	(char >= "a" && char <= "z") ||
	(char >= "A" && char <= "Z") ||
	(char >= "0" && char <= "9") ||
	char === "_" ||
	char === "." ||
	char === "-";

/** The import refuses any other name. */
const toolName = (name: string): string =>
	[...name]
		.slice(0, TOOL_NAME_MAX)
		.map((char) => (isNameChar(char) ? char : "_"))
		.join("");

/** Text for `copilot sessions import`. Past calls are its own call and result records. Ends on an answer. */
export function copilotSeed(handoff: Handoff, { ids, clock }: CopilotSeedOptions): string {
	const timestamp = isoTime(clock.nowMs());
	const rows: object[] = [
		{ type: "session", version: 1, externalId: ids.newId(), createdAt: timestamp, title: seedTitle(handoff) },
	];
	for (const turn of seedTurns(handoff)) {
		rows.push({
			type: "message",
			id: ids.newId(),
			timestamp,
			role: turn.kind === "answer" ? "assistant" : "user",
			content: [{ type: "text", text: turn.text }],
		});
		if (turn.kind !== "answer") continue;
		const calls = turn.calls.map((call) => ({ ...call, id: ids.newId() }));
		for (const { id, name, input } of calls)
			rows.push({ type: "tool-call", id, timestamp, name: toolName(name), arguments: input });
		for (const { id, result, failed, open } of calls) {
			if (open) continue;
			const said = failed ? { success: false, error: { message: result } } : { success: true, content: result };
			rows.push({ type: "tool-result", id: ids.newId(), timestamp, toolCallId: id, ...said });
		}
	}
	return rows.map((row) => `${stringifyJson(row)}\n`).join("");
}
