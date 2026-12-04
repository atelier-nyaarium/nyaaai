// What a branch of a conversation record holds.

import type { Thread } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import { cut, DAMAGED_STEP, joined, opened, ran, read, rewind, runs, said, settled, step, summary } from "./threadKit";

////////////////////////////////
//  Helpers

const branch = (name: string, events: ThreadEvent[], rows: string[], thread?: Thread): CaseSource => ({
	kind: "thread.branch",
	name: `branch-${name}`,
	input: { events, rows, ...(thread === undefined ? {} : { thread }) },
});

const SPEND = { tokens: { input: 1, output: 2 }, cost: { usd: 0.5, estimated: false } };

/** A summary of `r1` with a read, made in `r2`. */
const SUMMARIZED: ThreadEvent[] = [
	...ran(1, 1),
	...opened(2, 5),
	summary("x1", "r2", 6, { covers: runs("r1"), restored: [read("d1")], ...SPEND }),
	step("r2", "s2", 7),
	settled("r2", 8),
	...ran(3, 10),
];

////////////////////////////////
//  Cases

export const branchCases: CaseSource[] = [
	branch(
		"the-rows-shown-through-its-row-keep-their-ids",
		[
			{ kind: "configured", model: "m/one", effort: "high" },
			{ kind: "slots", on: { kind: "thread" }, name: "host", value: { tab: 1 } },
			{ kind: "runStarted", id: "r1", at: 1, slots: { host: "kept" } },
			said("m1", 1),
			{ kind: "messageBound", message: "m1", runId: "r1", startsRun: true },
			{ ...step("r1", "a1", 2), ...SPEND },
			...joined("j1", "r1", 3),
			step("r1", "a2", 4),
			{ kind: "messageTaken", message: "j1", after: "a1" },
			settled("r1", 5),
			{ kind: "titled", title: "Mine", by: "person" },
			{ kind: "usage", id: "u1", runId: "r1", at: 6, purpose: "title", ...SPEND },
			{ kind: "usage", id: "u2", at: 6, ...SPEND },
			{ kind: "custom", id: "c1", at: 7, owner: "host", payload: { rules: "a" } },
			said("q1", 8),
			...ran(2, 9),
		],
		["m1", "a1", "j1", "a2", "c1", "q1", "s2", "nobody"],
	),
	branch(
		"rewound-runs-stay-behind",
		[...ran(1, 1), ...ran(2, 5), ...ran(3, 10), rewind("w1", 20, "m2", "r2", "r3")],
		["s1", "s3"],
	),
	branch("the-working-run-stays-behind", [...ran(1, 1), ...opened(2, 5), step("r2", "s2", 6)], ["s1", "s2"]),
	branch("a-summary-brings-its-reads", SUMMARIZED, ["x1", "s2"]),
	branch(
		"a-compact-cut-above-the-row-arrives-as-its-summary",
		[
			...ran(1, 1),
			...ran(2, 5),
			...ran(3, 10),
			{ ...cut("c1", 20, "r1"), mode: "compact", summary: { text: "above", ...SPEND } },
		],
		["s1", "s2", "s3"],
	),
	branch("a-clear-cut-above-the-row-deletes-what-it-hides", [...SUMMARIZED, cut("c1", 20, "r2")], ["s2", "s3"]),
	branch(
		"a-later-cut-is-kept-and-the-one-hiding-the-row-is-dropped",
		[
			...ran(1, 1),
			...ran(2, 5),
			...ran(3, 10),
			...ran(4, 15),
			cut("c1", 20, "r1", "one"),
			cut("c2", 21, "r3", "two"),
		],
		["s2", "s4"],
	),
	branch(
		"a-cut-voided-by-a-rewind-is-not-carried",
		[
			...ran(1, 1),
			...ran(2, 5),
			...ran(3, 10),
			...ran(4, 15),
			cut("c1", 20, "r1", "one"),
			cut("c2", 21, "r3", "two"),
			rewind("w1", 22, "m3", "r3", "r4"),
		],
		["s2", "s4"],
	),
	branch("damaged-and-unknown-rows-and-the-root-are-carried", [], ["v1", "m1"], {
		...DAMAGED_STEP,
		branchedFrom: { thread: "t0", entry: "m0", root: "root" },
		convertedFrom: { cli: "claude", path: "a.jsonl" },
		pruned: SPEND,
		runs: [{ id: "r1", startedAt: 1, settledAt: 3, end: "done", from: "t0" }],
	}),
];
