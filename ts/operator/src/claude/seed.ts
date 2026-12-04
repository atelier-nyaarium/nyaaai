// Claude Code session files from handoffs.

import { seedTitle, seedTurns } from "@nyaaai/contract/handoff";
import type { Ids } from "@nyaaai/contract/id";
import { stringifyJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import { type Clock, isoTime } from "@nyaaai/contract/time";
import { isFileName } from "./sessionRow";

////////////////////////////////
//  Interfaces & Types

export interface ClaudeSeedOptions {
	/** Claude Code takes UUIDs only. */
	ids: Ids;
	clock: Clock;
	/** The new session's folder. */
	folder: string;
}

export interface ClaudeSeed {
	sessionId: string;
	/** The session file's text. */
	text: string;
}

////////////////////////////////
//  Constants

/** Versions the file is proven on. */
export const CLAUDE_SEED_VERSIONS: readonly string[] = ["2.1.335", "2.1.336"];

/** A longer name ends in an unknown hash. */
const PROJECT_NAME_MAX = 200;

////////////////////////////////
//  Functions & Helpers

const isPlain = (char: string): boolean =>
	(char >= "a" && char <= "z") || (char >= "A" && char <= "Z") || (char >= "0" && char <= "9");

/** A resolved folder's session file, below `projects`; absent when the place is not known. */
export function claudeSessionPlace(folder: string, sessionId: string): string | undefined {
	if (folder.length > PROJECT_NAME_MAX || !isFileName(sessionId)) return undefined;
	const name = folder
		.split("")
		.map((char) => (isPlain(char) ? char : "-"))
		.join("");
	return `${name}/${sessionId}.jsonl`;
}

/** Past calls are `tool_use` parts, each answered in the next row. Ends on an answer. */
export function claudeSeed(handoff: Handoff, { ids, clock, folder }: ClaudeSeedOptions): ClaudeSeed {
	const sessionId = ids.newId();
	const timestamp = isoTime(clock.nowMs());
	let parentUuid: string | null = null;
	const rows: object[] = [];
	const row = (type: "user" | "assistant", content: unknown, keys: object = {}) => {
		const uuid = ids.newId();
		rows.push({
			type,
			uuid,
			parentUuid,
			sessionId,
			timestamp,
			cwd: folder,
			...keys,
			message: { role: type, content },
		});
		parentUuid = uuid;
	};
	for (const turn of seedTurns(handoff)) {
		if (turn.kind !== "answer") {
			row("user", turn.text, turn.kind === "opening" ? { isCompactSummary: true } : {});
			continue;
		}
		const calls = turn.calls.map((call) => ({ ...call, id: ids.newId() }));
		row("assistant", [
			...(turn.text === "" ? [] : [{ type: "text", text: turn.text }]),
			...calls.map(({ id, name, input }) => ({ type: "tool_use", id, name, input })),
		]);
		if (calls.length === 0) continue;
		row(
			"user",
			calls.map(({ id, result, failed }) => ({
				type: "tool_result",
				tool_use_id: id,
				content: result,
				...(failed ? { is_error: true } : {}),
			})),
		);
	}
	rows.push({ type: "custom-title", customTitle: seedTitle(handoff), sessionId });
	return { sessionId, text: rows.map((held) => `${stringifyJson(held)}\n`).join("") };
}
