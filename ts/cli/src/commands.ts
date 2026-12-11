// Adapter commands.

import { readFileSync } from "node:fs";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";
import { type Command, command, HostRequestFailed, type RunContext } from "@nyaaai/adapter/runtime";
import { platformFetch } from "@nyaaai/agentic/fetch";
import {
	addPasted,
	approveHeld,
	autoUpdateHeld,
	type HeldPorts,
	listHeld,
	removeHeld,
	reviewHeld,
	rollBackHeld,
	trustHeld,
	updateHeld,
} from "@nyaaai/agentic/sources/held";
import { parseSource } from "@nyaaai/agentic/sources/parse";
import { parseJson } from "@nyaaai/contract/json";
import {
	ApplyCommand,
	CutOutcome,
	PlanCommand,
	PlanOutcome,
	type SummarizeRequest,
} from "@nyaaai/contract/shapes/sessionCut";
import { MoveCommand, MoveOutcome } from "@nyaaai/contract/shapes/sessions";
import {
	AddCommand,
	AutoUpdateCommand,
	ChangedOutcome,
	HashCommand,
	ListCommand,
	ListedOutcome,
	ParseCommand,
	Pasted,
	ReviewCommand,
	ReviewedOutcome,
	SourceCommand,
	TrustCommand,
} from "@nyaaai/contract/shapes/sources";
import { systemScheduler } from "@nyaaai/contract/time";
import { cutSession, indexSession, planCut } from "@nyaaai/operator/claude/sessionCut";
import { fileCutPorts, sessionLines } from "@nyaaai/operator/claude/sessionFile";
import { moveSession } from "@nyaaai/operator/sessions";
import { diskFolder } from "@nyaaai/process/folder";

//////////////////////////////
//  Constants

/** Host summary request. */
export const SUMMARIZE = "sessionCut.summarize";

/** The lock's file, inside the store's folder. */
const LOCK_FILE = "sources.lock.json";

/** The tool's own name, as its requests say it. */
const USER_AGENT = `nyaaai-cli/${versionOf()}`;

//////////////////////////////
//  Functions & Helpers

/** The version the package's own manifest names. */
function versionOf(): string {
	const held = parseJson(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
	const version = typeof held === "object" && held !== null && "version" in held ? held.version : undefined;
	return typeof version === "string" ? version : "0.0.0";
}

/** The ports of a sources command. */
async function heldPorts(input: { store: string }, context: RunContext): Promise<HeldPorts> {
	await mkdir(input.store, { recursive: true });
	return {
		store: await diskFolder(input.store),
		temp: () => `.incoming-${context.ids.newId()}`,
		open: async (path) => {
			try {
				return await diskFolder(path);
			} catch {
				return undefined;
			}
		},
		fetch: platformFetch(systemScheduler),
		userAgent: USER_AGENT,
		signal: context.signal,
		clock: context.clock,
		ids: context.ids,
		lockFile: join(input.store, LOCK_FILE),
	};
}

export const COMMANDS: ReadonlyMap<string, Command> = new Map([
	[
		"sessionCut.plan",
		command(PlanCommand, PlanOutcome, async (input) =>
			planCut(await indexSession(sessionLines(input.source)), input.request, input.cliVersion),
		),
	],
	[
		"sessionCut.apply",
		command(ApplyCommand, CutOutcome, (input, context) => {
			const ports = fileCutPorts({
				source: input.source,
				out: input.out,
				cliVersion: input.cliVersion,
				...(input.keepOutOf === undefined ? {} : { keepOutOf: input.keepOutOf }),
				summarize: async (given: SummarizeRequest) => {
					const summary = await context.request(SUMMARIZE, given);
					if (typeof summary !== "string") throw new HostRequestFailed("the summary is not text");
					return summary;
				},
			});
			return cutSession({ ...ports, ids: context.ids, clock: context.clock }, input.request);
		}),
	],
	[
		"sessions.move",
		command(MoveCommand, MoveOutcome, (input, context) =>
			moveSession(input.cli, input.id, input.folder, { signal: context.signal }),
		),
	],
	["sources.parse", command(ParseCommand, Pasted, async (input) => parseSource(input.text))],
	[
		"sources.add",
		command(AddCommand, ReviewedOutcome, async (input, context) =>
			addPasted(await heldPorts(input, context), input.text, input.as),
		),
	],
	[
		"sources.review",
		command(ReviewCommand, ReviewedOutcome, async (input, context) =>
			reviewHeld(await heldPorts(input, context), input.id, input.hash),
		),
	],
	[
		"sources.approve",
		command(HashCommand, ChangedOutcome, async (input, context) =>
			approveHeld(await heldPorts(input, context), input.id, input.hash),
		),
	],
	[
		"sources.rollBack",
		command(HashCommand, ChangedOutcome, async (input, context) =>
			rollBackHeld(await heldPorts(input, context), input.id, input.hash),
		),
	],
	[
		"sources.autoUpdate",
		command(AutoUpdateCommand, ChangedOutcome, async (input, context) =>
			autoUpdateHeld(await heldPorts(input, context), input.id, input.on),
		),
	],
	[
		"sources.update",
		command(SourceCommand, ChangedOutcome, async (input, context) =>
			updateHeld(await heldPorts(input, context), input.id),
		),
	],
	[
		"sources.trust",
		command(TrustCommand, ListedOutcome, async (input, context) =>
			trustHeld(await heldPorts(input, context), input.author, input.on),
		),
	],
	[
		"sources.remove",
		command(SourceCommand, ListedOutcome, async (input, context) =>
			removeHeld(await heldPorts(input, context), input.id),
		),
	],
	[
		"sources.list",
		command(ListCommand, ListedOutcome, async (input, context) => listHeld(await heldPorts(input, context))),
	],
]);
