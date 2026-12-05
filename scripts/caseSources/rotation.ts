// What a rotation covers, the window it sizes against, the summary cap and the summarizer's chunks.

import type { HistoryMessages, HistoryPart, HistoryRun, HistoryStep } from "@nyaaai/contract/shapes/history";
import type { CallEffect, Coverage } from "@nyaaai/contract/shapes/thread";
import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Interfaces & Types

interface PlanInput {
	runs: HistoryRun[];
	budget: { poolTokens: number; keepTokens: number; summaryTokens: number };
	charsPerToken?: number;
	current: string;
	locked?: string[];
	carried?: number;
	covers?: Coverage;
}

////////////////////////////////
//  Helpers

const window = (name: string, views: (object | null)[]): CaseSource => ({
	kind: "rotation.window",
	name: `window-${name}`,
	input: { views },
});

const plan = (name: string, input: PlanInput): CaseSource => ({
	kind: "rotation.plan",
	name: `plan-${name}`,
	input: { charsPerToken: 1, ...input },
});

const cap = (name: string, summary: string, maxSize: number): CaseSource => ({
	kind: "rotation.summaryCap",
	name: `summary-cap-${name}`,
	input: { summary, maxSize },
});

const chunk = (name: string, text: string, maxChars: number): CaseSource => ({
	kind: "rotation.chunk",
	name: `chunk-${name}`,
	input: { text, maxChars },
});

const cut = (name: string, rows: Array<[string, number]>): CaseSource => ({
	kind: "rotation.cut",
	name: `cut-${name}`,
	input: { rows: rows.map(([text, room]) => ({ text, room })) },
});

const rooms = (name: string, lengths: number[], left: number): CaseSource => ({
	kind: "rotation.rooms",
	name: `rooms-${name}`,
	input: { lengths, left },
});

const budget = (poolTokens: number, keepTokens: number) => ({ poolTokens, keepTokens, summaryTokens: 0 });

const said = (id: string, chars: number) => ({ id, text: id.padEnd(chars, ".") });
const leading = (...messages: { id: string; text: string }[]): HistoryMessages => ({ messages });
const after = (step: string, ...messages: HistoryMessages["messages"]): HistoryMessages => ({
	after: step,
	messages,
});
const trailing = (...messages: { id: string; text: string }[]): HistoryMessages => ({ last: true, messages });

const step = (id: string, ...parts: HistoryPart[]): HistoryStep => ({ id, producer: { model: "m/one" }, parts });
const text = (chars: number): HistoryPart => ({ kind: "text", text: "t".repeat(chars) });
/** Tool `read` with `{}`: six characters plus the result. */
const call = (index: number, result: string, effect?: CallEffect): HistoryPart => ({
	kind: "call",
	index,
	tool: "read",
	arguments: "{}",
	result,
	isError: false,
	...(effect === undefined ? {} : { effect }),
});
const run = (runId: string, messages: HistoryMessages[], steps: HistoryStep[]): HistoryRun => ({
	runId,
	messages,
	steps,
});

const read = (file: string, from: number, to: number): CallEffect => ({ kind: "read", file, from, to });
const LONG = "x".repeat(200);
const RESULT = "r".repeat(200);

/** 636 characters. `r1.1/0` is covered by a wider read, `r0.1/0` by a write. */
const STALE: HistoryRun[] = [
	run("r0", [leading({ id: "m0", text: "look" })], [step("r0.1", call(0, LONG, read("g", 1, 5)))]),
	run(
		"r1",
		[leading({ id: "m1", text: "go" })],
		[
			step("r1.1", call(0, LONG, read("f", 1, 10))),
			step("r1.2", call(0, LONG, read("f", 1, 20)), call(1, "ok", { kind: "written", files: ["g"] })),
			step("r1.3", text(4)),
		],
	),
];

/** 150 characters each. */
const wide = (n: number): HistoryRun => run(`r${n}`, [leading(said(`m${n}`, 50))], [step(`r${n}.1`, text(100))]);
const narrow = (n: number): HistoryRun => run(`r${n}`, [leading(said(`m${n}`, 10))], [step(`r${n}.1`, text(10))]);

const PRICED = (tiers: number[]) => ({
	prompt: [1, 1],
	completion: [2, 2],
	tiers: tiers.map((minPromptTokens) => ({ minPromptTokens, prompt: 1, completion: 2 })),
});

const SECTIONS = [
	"## Goal\nKeep the goal.\n",
	"## User instructions\nKeep the rule.\n",
	`## Decisions\n${"D".repeat(40)}\n`,
	`## Files and artifacts\n${"F".repeat(40)}\n`,
	`## Current state\n${"C".repeat(40)}\n`,
	"## Procedures\nKeep the steps.\n",
	"## Next steps\nFinish.\n",
].join("");

const REPEATED = `## Decisions\n${"D".repeat(40)}\n## Goal\nKeep it.\n## Decisions\n${"E".repeat(40)}\n`;

/** The fence belongs to "Procedures", never trimmed. */
const FENCED = `## Procedures\n\`\`\`\n## Decisions\n${"P".repeat(40)}\n\`\`\`\n## Decisions\n${"D".repeat(40)}\n`;

////////////////////////////////
//  Cases

export const rotationCases: CaseSource[] = [
	window("no-view-is-a-128k-window", [null]),
	window("a-900k-window-reserves-64k-of-output", [{ promptLimit: 900_000 }]),
	window("just-under-900k-reserves-32k", [{ promptLimit: 899_999 }]),
	window("a-small-window-caps-each-reserve-at-a-quarter", [{ promptLimit: 32_768 }]),
	window("a-tiny-window", [{ promptLimit: 100 }]),
	window("the-first-priced-tier-above-zero-caps-the-prompt", [
		{ promptLimit: 1_000_000, price: PRICED([0, 200_000, 500_000]) },
	]),
	window("a-free-model-has-no-tier", [{ promptLimit: 1_000_000, price: "free" }]),
	window("an-output-limit-below-the-reserve-is-the-reserve", [{ promptLimit: 128_000, outputLimit: 500 }]),
	window("the-tightest-is-the-smallest-pool-and-the-first-on-a-tie", [
		{ promptLimit: 1_000_000 },
		{ promptLimit: 32_768 },
		{ promptLimit: 32_768, price: "unknown" },
	]),
	window("no-tightest-when-a-view-is-missing", [{ promptLimit: 32_768 }, null]),

	plan("under-the-pool-nothing-goes-and-locked-elisions-stay", {
		runs: STALE,
		budget: budget(636, 1),
		current: "r1",
		locked: ["r1.1/0"],
		covers: { runs: [], steps: [], messages: [], affectedRuns: ["r1"], elided: ["r1.1/0"] },
	}),
	plan("carried-text-counts-toward-the-pool", {
		runs: STALE,
		budget: budget(636, 636),
		current: "r1",
		carried: 1,
	}),
	plan("stale-reads-go-first-and-may-be-enough", {
		runs: STALE,
		budget: budget(635, 635),
		current: "r1",
	}),
	plan("the-oldest-runs-go-first", {
		runs: [wide(1), wide(2), narrow(3)],
		budget: budget(300, 200),
		current: "r3",
	}),
	plan("the-current-run-and-the-last-messages-run-never-go-whole", {
		runs: [narrow(1), wide(2), wide(3)],
		budget: budget(75, 50),
		charsPerToken: 4,
		current: "r1",
	}),
	plan("the-current-runs-newest-step-stays", {
		runs: [
			run(
				"r1",
				[leading({ id: "m1", text: "go" })],
				[step("r1.1", text(100)), step("r1.2", text(100)), step("r1.3", text(100)), step("r1.4", text(100))],
			),
		],
		budget: budget(300, 1),
		current: "r1",
	}),
	plan("the-last-message-stays-when-its-step-goes", {
		runs: [
			run(
				"r1",
				[leading(said("m1", 40)), after("r1.1", said("m2", 40))],
				[step("r1.1", text(100)), step("r1.2", text(100))],
			),
		],
		budget: budget(200, 1),
		current: "r1",
	}),
	plan("a-correction-is-not-the-last-message", {
		runs: [
			run(
				"r1",
				[leading(said("m1", 40)), after("r1.1", { ...said("m2", 40), engine: true })],
				[step("r1.1", text(100)), step("r1.2", text(100))],
			),
		],
		budget: budget(200, 1),
		current: "r1",
	}),
	plan("a-leading-message-leaves-with-the-first-step", {
		runs: [
			run(
				"r1",
				[leading(said("m1", 30)), after("r1.1", said("m2", 30)), after("r1.2", said("m3", 30))],
				[step("r1.1", text(100)), step("r1.2", text(100)), step("r1.3", text(100))],
			),
		],
		budget: budget(300, 250),
		current: "r1",
	}),
	plan("a-last-group-is-not-leading-and-stays", {
		runs: [
			run(
				"r1",
				[leading(said("m1", 30)), trailing(said("m2", 30), said("m3", 30))],
				[step("r1.1", text(100)), step("r1.2", text(100))],
			),
		],
		budget: budget(250, 200),
		current: "r2",
	}),
	plan("the-merged-coverage-carries-the-earlier-coverage", {
		runs: [
			run("r1", [leading(said("m1", 50))], [step("r1.1", call(0, LONG, read("f", 1, 10)))]),
			wide(2),
			narrow(3),
		],
		budget: budget(300, 200),
		current: "r3",
		locked: ["r1.1/0"],
		covers: {
			runs: ["r0"],
			steps: [{ runId: "r1", stepId: "r1.0" }],
			messages: [{ runId: "r1", messageId: "m0" }],
			affectedRuns: ["r0"],
			elided: ["r1.1/0"],
		},
	}),

	cap("under-the-cap-is-unchanged", SECTIONS, SECTIONS.length),
	cap("files-and-artifacts-trim-first-and-fit-exactly", SECTIONS, SECTIONS.length - 10),
	cap("then-current-state-then-decisions", SECTIONS, SECTIONS.length - 80),
	cap("past-the-three-sections-the-end-is-cut", SECTIONS, 100),
	cap("no-heading-cuts-the-end", "y".repeat(50), 20),
	cap("a-repeated-section-trims-each-time", REPEATED, REPEATED.length - 60),
	cap("a-heading-in-fenced-code-opens-no-section", FENCED, FENCED.length - 10),

	chunk("a-blank-line-past-half-is-the-boundary", "aaaa\nbb\n\ncccc\ndddd", 12),
	chunk("a-line-break-when-no-blank-line-is-past-half", "aaaa\nbbbb", 8),
	chunk("a-hard-cut-when-no-break-is-past-half", "a\n\nbbbbbbbbbbbb", 8),
	chunk("the-breaks-at-a-cut-go-to-neither-side", "\n\n\nabcdefgh", 4),
	chunk("a-hard-cut-never-splits-a-pair", "\u{1F600}\u{1F600}\u{1F600}", 1),
	chunk("text-within-the-size-is-whole", "abcd", 4),
	chunk("empty-text-is-an-empty-chunk", "", 8),

	cut("a-text-past-its-room-keeps-a-head-and-the-marker", [
		[RESULT, 200],
		[RESULT, 250],
		[RESULT, 100],
		[RESULT, 30],
		[RESULT, 0],
	]),
	cut("a-head-never-splits-a-pair", [["\u{1F600}".repeat(60), 101]]),

	rooms("one-long-result-beside-short-ones-stays-whole", [300, 20, 20, 20], 400),
	rooms("long-results-share-what-the-short-ones-leave", [500, 400, 120, 20], 400),
];
