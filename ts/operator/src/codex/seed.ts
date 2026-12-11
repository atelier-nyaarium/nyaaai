// What a new Codex thread is given.

import { paragraphs, type SeedTurn, seedCallText, seedTitle, seedTurns } from "@nyaaai/contract/handoff";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import { summaryStands } from "../prompts";

////////////////////////////////
//  Interfaces & Types

export interface CodexSeed {
	/** The thread's name. */
	name: string;
	/** Appended to what its model sees. */
	items: object[];
}

interface Said {
	role: "user" | "assistant";
	text: string;
}

////////////////////////////////
//  Constants

/** Versions the seed is proven on. */
export const CODEX_SEED_VERSIONS: readonly string[] = ["0.164.0"];

////////////////////////////////
//  Functions

/**
 * Messages only: a past call is text in the answer that made it, and answers in a row are one message,
 * so a seed read back and written again is the same seed.
 */
export function codexItems(turns: readonly SeedTurn[]): object[] {
	const said: Said[] = [];
	for (const turn of turns) {
		if (turn.kind !== "answer") {
			said.push({ role: "user", text: turn.text });
			continue;
		}
		const text = paragraphs([...(turn.text === "" ? [] : [turn.text]), ...turn.calls.map(seedCallText)]);
		const last = said.at(-1);
		if (last?.role === "assistant") last.text = paragraphs([last.text, text]);
		else said.push({ role: "assistant", text });
	}
	return said.map(({ role, text }) => ({
		type: "message",
		role,
		content: [{ type: role === "user" ? "input_text" : "output_text", text }],
	}));
}

/** Ends on an answer. */
export const codexSeed = (handoff: Handoff): CodexSeed => ({
	name: seedTitle(handoff),
	items: codexItems(seedTurns(handoff)),
});

/** What a thread compacted from another is given: the summary where a seed opens, then the turns kept. */
export function codexCompacted(kept: Handoff, summary: string): object[] {
	const [, ...turns] = seedTurns(kept);
	return codexItems([{ kind: "opening", text: summaryStands({ summary }) }, ...turns]);
}
