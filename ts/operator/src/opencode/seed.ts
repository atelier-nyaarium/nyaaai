// OpenCode session import files.

import type { Ids } from "@nyaaai/contract/id";
import { stringifyJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import type { Clock } from "@nyaaai/contract/time";
import { seedMessages } from "../handoff";
import { handoffTitle } from "../prompts";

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

/** Text for `opencode session import`; ends on an answer. */
export function openCodeSeed(handoff: Handoff, options: OpenCodeSeedOptions): string {
	const { ids, folder, model, agent = "build" } = options;
	const now = options.clock.nowMs();
	const id = `ses_${ids.newId()}`;
	const messages = seedMessages(handoff).map(({ kind, text }) => {
		const id = `msg_${ids.newId()}`;
		if (kind !== "answer") return { id, type: "user", text, time: { created: now } };
		return {
			id,
			type: "assistant",
			agent,
			model: model ?? NO_MODEL,
			content: [{ type: "text", text }],
			// An import drops uncompleted answers.
			time: { created: now, completed: now },
		};
	});
	return stringifyJson({
		info: {
			id,
			projectID: "global",
			title: handoffTitle({ cli: handoff.from.cli }),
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
