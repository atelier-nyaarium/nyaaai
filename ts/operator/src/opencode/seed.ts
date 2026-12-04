// OpenCode session import files.

import { seedTitle, seedTurns } from "@nyaaai/contract/handoff";
import type { Ids } from "@nyaaai/contract/id";
import { stringifyJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import type { Clock } from "@nyaaai/contract/time";

////////////////////////////////
//  Interfaces & Types

export interface OpenCodeModel {
	providerID: string;
	id: string;
}

export interface OpenCodeSeedOptions {
	ids: Ids;
	clock: Clock;
	/** The new session's folder. */
	folder: string;
	/** Absent leaves OpenCode's own choice. */
	model?: OpenCodeModel;
	/** `build` when absent. */
	agent?: string;
}

////////////////////////////////
//  Constants

/** Versions the import is proven on. */
export const OPENCODE_SEED_VERSIONS: readonly string[] = ["2.4.3"];

/** An answer must name a model. */
const NO_MODEL: OpenCodeModel = { providerID: "handoff", id: "handoff" };

////////////////////////////////
//  Functions & Helpers

/** Text for `opencode session import`. Past calls are tool parts of their answer. Ends on an answer. */
export function openCodeSeed(handoff: Handoff, options: OpenCodeSeedOptions): string {
	const { ids, folder, model, agent = "build" } = options;
	const now = options.clock.nowMs();
	const id = `ses_${ids.newId()}`;
	// An import drops what is not completed.
	const time = { created: now, completed: now };
	const messages = seedTurns(handoff).map((turn) => {
		const id = `msg_${ids.newId()}`;
		if (turn.kind !== "answer") return { id, type: "user", text: turn.text, time: { created: now } };
		// A failed one too: a model is not sent an imported part in the error state.
		const calls = turn.calls.map(({ name, input, result }) => ({
			type: "tool",
			id: `call_${ids.newId()}`,
			name,
			state: { status: "completed", input, content: [{ type: "text", text: result }] },
			time,
		}));
		return {
			id,
			type: "assistant",
			agent,
			model: model ?? NO_MODEL,
			content: [...(turn.text === "" ? [] : [{ type: "text", text: turn.text }]), ...calls],
			time,
		};
	});
	return stringifyJson({
		info: {
			id,
			projectID: "global",
			title: seedTitle(handoff),
			agent,
			...(model ? { model } : {}),
			cost: 0,
			tokens: { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } },
			time: { created: now, updated: now },
			location: { directory: folder },
		},
		messages,
	});
}
