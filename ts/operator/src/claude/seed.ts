// Claude Code session files from handoffs.

import { seedMessages, seedTitle } from "@nyaaai/contract/handoff";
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
export const CLAUDE_SEED_VERSIONS: readonly string[] = ["2.1.335"];

/** A longer name ends in an unknown hash. */
const PROJECT_NAME_MAX = 200;

const ROW_KEYS = { opening: { isCompactSummary: true }, calls: { isMeta: true }, message: {}, answer: {} };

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

/** Ends on an answer. */
export function claudeSeed(handoff: Handoff, { ids, clock, folder }: ClaudeSeedOptions): ClaudeSeed {
	const sessionId = ids.newId();
	const timestamp = isoTime(clock.nowMs());
	let parentUuid: string | null = null;
	const rows: object[] = [];
	for (const { kind, text } of seedMessages(handoff)) {
		const uuid = ids.newId();
		const said = kind === "answer";
		rows.push({
			type: said ? "assistant" : "user",
			uuid,
			parentUuid,
			sessionId,
			timestamp,
			cwd: folder,
			...ROW_KEYS[kind],
			message: said ? { role: "assistant", content: [{ type: "text", text }] } : { role: "user", content: text },
		});
		parentUuid = uuid;
	}
	rows.push({ type: "custom-title", customTitle: seedTitle(handoff), sessionId });
	return { sessionId, text: rows.map((row) => `${stringifyJson(row)}\n`).join("") };
}
