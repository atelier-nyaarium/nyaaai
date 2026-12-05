// Conversation fit cases: results held to their rooms, and requests held to a window. Run with bun scripts/cases.ts.

import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import type { Json } from "./codecFixtures";
import { calls, OPTIONS, ok, PATH_A, READ, run, says } from "./conversation";
import { A, GO, KEY, LUNA, OPUS, START } from "./lifecycleKit";
import { call, opened, result, settled, step } from "./threadKit";

////////////////////////////////
//  Constants

/** A step share of about five thousand characters. */
const SMALL = 4000;

/** Holds the history whole at four characters a token, and none of it at what a refusal teaches. */
const WINDOW = 16_000;

/** Under the top alone. */
const TINY = 100;

const THEN = START - 10_000;

/** OpenRouter's refusal of a request over the window. */
const TOO_LONG = {
	status: 400,
	headers: [["content-type", "application/json"]],
	chunks: [
		'{"error":{"code":400,"message":"This endpoint\'s maximum context length is 16000 tokens. However, you requested about 17600 tokens."}}',
	],
};

const NOTES = {
	name: "notes",
	description: "Reads the notes.",
	inputSchema: { type: "object", properties: {}, additionalProperties: false },
	pinned: true,
};

const COMPACTS = { ...OPTIONS, tools: [{ ...READ, restores: true }, NOTES] };

/** The resultCeiling, and a little past it. */
const PAST_CEILING = "z".repeat(64_100);

////////////////////////////////
//  Functions & Helpers

const path = (file: string): string => JSON.stringify({ path: file });

/** A finished run that read a file. */
function past(n: number, file: string, text: string): ThreadEvent[] {
	const at = THEN + n * 100;
	return [
		...opened(n, at),
		step(`r${n}`, `s${n}`, at + 1, [{ kind: "call", index: 0, tool: "read", arguments: path(file) }]),
		result(`r${n}`, `s${n}`, 0, { result: { text, isError: false } }),
		settled(`r${n}`, at + 2),
	];
}

const record = (...events: ThreadEvent[][]): Json => ({ id: "t1", model: LUNA, events: events.flat() });

/** Two runs that are most of the first request. */
const READ_TWICE = record(past(1, "a", "a".repeat(4000)), past(2, "b", "b".repeat(4000)));

const apply = (...events: ThreadEvent[]): Json => ({ kind: "apply", events });

const read = (file: string, text: string): Json => ({
	...ok(text),
	effect: { kind: "read", file, from: 1, to: 400 },
});

/** Over a window, the first route OpenRouter and the second OpenCode. */
const twoRoutes = (first: number, second: number): Json => ({
	entries: [A, GO],
	keys: { a: KEY, go: KEY },
	promptLimits: { [`openrouter ${LUNA}`]: first, [`opencode ${LUNA}`]: second },
});

////////////////////////////////
//  Cases

export const fitCases: CaseSource[] = [
	run("fit-a-cut-result-drops-what-it-claims-was-shown-and-the-host-hears-it", {
		promptLimits: { [LUNA]: SMALL },
		exchanges: [calls(["read", PATH_A], ["write", '{"path":"b","text":"t"}'], ["read", path("c")]), says("Done.")],
		host: {
			answers: {
				read: [read("a", "x".repeat(6000)), read("c", "Short.")],
				write: [
					{
						...ok("y".repeat(6000)),
						effect: { kind: "written", files: ["b"], views: [{ file: "b", hash: "b1", whole: true }] },
					},
				],
			},
			states: [],
		},
	}),
	run("fit-a-result-a-host-lands-itself-is-held-to-the-ceiling", {
		steps: [
			apply(
				...opened(1, START),
				step("r1", "s1", START, [call(0)]),
				result("r1", "s1", 0, {
					result: { text: PAST_CEILING, isError: false },
					effect: { kind: "read", file: "a", from: 1, to: 9 },
				}),
				settled("r1", START),
			),
		],
	}),
	run("fit-a-request-over-the-first-routes-window-goes-to-the-larger", {
		...twoRoutes(TINY, SMALL),
		exchanges: [says("Done.")],
	}),
	run("fit-no-route-holds-the-top-ends-before-a-summary", {
		rows: [LUNA, OPUS],
		promptLimits: { [LUNA]: TINY },
		thread: READ_TWICE,
		options: COMPACTS,
		host: { answers: {}, states: [], compactor: { model: OPUS } },
	}),
	run("fit-an-overflow-healed-by-one-refit", {
		promptLimits: { [LUNA]: WINDOW },
		thread: READ_TWICE,
		host: { answers: {}, states: [], compactor: null },
		exchanges: [TOO_LONG, says("Done.")],
	}),
	run("fit-a-refit-that-sheds-nothing-leaves-its-route-out", {
		...twoRoutes(SMALL, WINDOW),
		exchanges: [TOO_LONG, says("Done.")],
	}),
	run("fit-a-second-refusal-in-a-step-ends-in-the-notice", {
		promptLimits: { [LUNA]: WINDOW },
		thread: READ_TWICE,
		host: { answers: {}, states: [], compactor: null },
		exchanges: [TOO_LONG, TOO_LONG],
	}),
];
