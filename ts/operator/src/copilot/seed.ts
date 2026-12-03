// GitHub Copilot CLI session import files.

import type { Ids } from "@nyaaai/contract/id";
import { stringifyJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import { type Clock, isoTime } from "@nyaaai/contract/time";
import { seedMessages } from "../handoff";
import { handoffTitle } from "../prompts";

////////////////////////////////
//  Interfaces & Types

export interface CopilotSeedOptions {
	ids: Ids;
	clock: Clock;
}

////////////////////////////////
//  Constants

/** Versions the import is proven on. */
export const COPILOT_SEED_VERSIONS: readonly string[] = ["1.0.117"];

////////////////////////////////
//  Functions & Helpers

/** Text for `copilot sessions import`; ends on an answer. */
export function copilotSeed(handoff: Handoff, { ids, clock }: CopilotSeedOptions): string {
	const timestamp = isoTime(clock.nowMs());
	const session = {
		type: "session",
		version: 1,
		externalId: ids.newId(),
		createdAt: timestamp,
		title: handoffTitle({ cli: handoff.from.cli }),
	};
	const messages = seedMessages(handoff).map(({ kind, text }) => ({
		type: "message",
		id: ids.newId(),
		timestamp,
		role: kind === "answer" ? "assistant" : "user",
		content: [{ type: "text", text }],
	}));
	return [session, ...messages].map((row) => `${stringifyJson(row)}\n`).join("");
}
