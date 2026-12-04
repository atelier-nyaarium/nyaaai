// What a conversation record folds to.

import type { StepPart, Thread } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import {
	bound,
	call,
	cut,
	DAMAGED_STEP,
	joined,
	NO_COVER,
	opened,
	PRODUCER,
	ran,
	read,
	result,
	rewind,
	runs,
	said,
	settled,
	started,
	step,
	summary,
	text,
} from "./threadKit";

////////////////////////////////
//  Helpers

const SOURCE = { cli: "Other", sessionId: "abc", path: "/s/abc.jsonl" };

const fold = (name: string, events: ThreadEvent[], rest: { thread?: Thread; thoughts?: boolean } = {}): CaseSource => ({
	kind: "thread.fold",
	name: `fold-${name}`,
	input: { events, thoughts: rest.thoughts ?? true, ...(rest.thread === undefined ? {} : { thread: rest.thread }) },
});

const taken = (message: string, after?: string): ThreadEvent => ({
	kind: "messageTaken",
	message,
	...(after === undefined ? {} : { after }),
});

const THOUGHT: StepPart = { kind: "thought", type: "reasoning", segments: [{ kind: "content", text: "hm" }] };

/** A run a reader took from a CLI session. */
const IMPORTED: ThreadEvent[] = [
	{ kind: "runStarted", id: "r1", at: 1, source: SOURCE },
	said("m1", 1),
	bound("m1", "r1"),
	step("r1", "s1", 2, [text("Looking."), call(0, "Read"), call(1, "Bash")]),
	result("r1", "s1", 0),
	settled("r1", 3),
];

const CALLS: ThreadEvent[] = [
	...opened(1, 1),
	{
		...step("r1", "s1", 2, [THOUGHT, text(""), text("hi"), call(0), { ...call(1), wireId: "w1" }, call(2)]),
		producer: { ...PRODUCER, host: "h1" },
	},
	result("r1", "s1", 1, { effect: { kind: "read", file: "/work/a.ts", from: 1, to: 2 } }),
	result("r1", "s1", 2, { status: "failed", result: { text: "boom", isError: true } }),
	step("r1", "s2", 3, [THOUGHT, call(0)]),
	result("r1", "s2", 0),
	{ kind: "thoughtsRetired", runId: "r1", steps: [{ runId: "r1", stepId: "s2" }] },
	{ kind: "rotation", id: "o1", runId: "r1", at: 4, covers: { ...NO_COVER, elided: ["s2/0"] } },
];

/** A summary made in `r2` over `r1` and its own first step. */
const SUMMED: ThreadEvent[] = [
	...ran(1, 1),
	...opened(2, 10),
	step("r2", "s2", 11),
	summary("x1", "r2", 12, {
		covers: { ...NO_COVER, runs: ["r1"], steps: [{ runId: "r2", stepId: "s2" }], affectedRuns: ["r1", "r2"] },
		restored: [read("d1")],
	}),
	step("r2", "s3", 13),
	settled("r2", 14),
];

/** A summary of `r1` with a read, made in the working run `r3`. */
const CUT: ThreadEvent[] = [
	...ran(1, 1),
	...ran(2, 5),
	...opened(3, 10),
	summary("x1", "r3", 11, { covers: runs("r1"), restored: [read("d1")] }),
	step("r3", "s3", 12),
];

/** One compaction planned before the cut `c1`, one planned on it. */
const LATE: ThreadEvent[] = [
	summary("x2", "r3", 14, { after: "x1", covers: runs("r1", "r2") }),
	summary("x3", "r3", 15, {
		after: "c1",
		covers: { ...NO_COVER, steps: [{ runId: "r3", stepId: "s3" }], affectedRuns: ["r3"] },
	}),
];

/** A later summary over all three runs, voided by a rewind of the last. */
const REPLACED: ThreadEvent[] = [
	...ran(1, 1),
	...opened(2, 10),
	step("r2", "s2", 11),
	summary("x1", "r2", 12, { covers: runs("r1") }),
	settled("r2", 13),
	...opened(3, 20),
	summary("x2", "r3", 21, { after: "x1", covers: { ...runs("r1", "r2"), affectedRuns: ["r1", "r2", "r3"] } }),
	step("r3", "s3", 22),
	settled("r3", 23),
	rewind("w1", 30, "m3", "r3"),
];

const STACKED: ThreadEvent[] = [
	...ran(1, 1),
	...ran(2, 5),
	...ran(3, 10),
	...opened(4, 15),
	cut("c1", 16, "r1", "one"),
	cut("c2", 17, "r3", "two"),
];

const CROSSED: ThreadEvent[] = [...ran(1, 1), ...ran(2, 5), ...ran(3, 10), cut("c1", 20, "r2")];

////////////////////////////////
//  Cases

export const foldCases: CaseSource[] = [
	fold("a-join-sits-where-its-run-took-it", [
		...opened(1, 1),
		step("r1", "s1", 2),
		...joined("j1", "r1", 3),
		taken("j1", "s1"),
		step("r1", "s2", 4),
		...joined("j2", "r1", 5),
		...joined("j3", "r1", 5),
		{ kind: "messageWithdrawn", message: "j3" },
		settled("r1", 6),
		said("q1", 7),
		started("r2", 8),
		said("m2", 8),
		{ kind: "messagePrepared", message: "m2", files: "<files/>", note: "note" },
		bound("m2", "r2"),
		...joined("j4", "r2", 9),
		taken("j4"),
		step("r2", "s3", 10),
		...joined("j5", "r2", 11),
	]),
	fold("a-call-carries-its-result-or-says-none-is-known", CALLS),
	fold("no-thought-goes-back-when-the-model-changed", CALLS, { thoughts: false }),
	fold("a-summary-stands-in-for-what-it-covers", SUMMED),
	fold("a-rewind-voids-its-runs-and-a-summary-planned-on-them", [...SUMMED, rewind("w1", 20, "m2", "r2")]),
	fold("a-redo-brings-them-back", [...SUMMED, rewind("w1", 20, "m2", "r2"), { kind: "redo", rewind: "w1" }]),
	fold("a-rewind-keeps-a-summary-of-older-runs-and-drops-the-reads-its-run-made", [
		...ran(1, 1),
		...opened(2, 10),
		summary("x1", "r2", 11, { covers: runs("r1"), restored: [read("d1")] }),
		step("r2", "s2", 12),
		settled("r2", 13),
		rewind("w1", 20, "m2", "r2"),
	]),
	fold("each-summary-is-planned-on-the-one-before-it", [
		...ran(1, 1),
		...ran(2, 5),
		...opened(3, 10),
		summary("x1", "r3", 11, { covers: runs("r1"), restored: [read("d1")] }),
		summary("x2", "r3", 12, { after: "x1", covers: runs("r1", "r2"), restored: [read("d2")] }),
		summary("x3", "r3", 13, { after: "x1", covers: runs("r1"), restored: [read("d3")] }),
		{ kind: "rotation", id: "o1", runId: "r3", at: 14, after: "x2", covers: runs("r1", "r2") },
		{ kind: "rotation", id: "o2", runId: "r3", at: 15, after: "x2", covers: NO_COVER },
		step("r3", "s3", 16),
	]),
	fold("a-rewind-returns-the-head-to-the-summary-before", [
		...ran(1, 1),
		...opened(2, 10),
		step("r2", "s2", 11),
		summary("x1", "r2", 12, { covers: runs("r1") }),
		settled("r2", 13),
		...opened(3, 20),
		summary("x2", "r3", 21, { after: "x1", covers: runs("r1", "r2") }),
		{ kind: "rotation", id: "o1", runId: "r3", at: 22, after: "x2", covers: runs("r1", "r2") },
		step("r3", "s3", 23),
		settled("r3", 24),
		rewind("w1", 30, "m2", "r2", "r3"),
		...opened(4, 40),
		summary("x3", "r4", 41, { after: "x1", covers: runs("r1") }),
		step("r4", "s4", 42),
	]),
	fold("a-join-whose-step-is-covered-trails-its-run", [
		...opened(1, 1),
		step("r1", "s1", 2),
		...joined("j1", "r1", 3),
		taken("j1", "s1"),
		step("r1", "s2", 4),
		...joined("j2", "r1", 5),
		taken("j2", "s2"),
		step("r1", "s3", 6),
		summary("x1", "r1", 7, {
			covers: {
				...NO_COVER,
				steps: [{ runId: "r1", stepId: "s1" }],
				messages: [{ runId: "r1", messageId: "m1" }],
				affectedRuns: ["r1"],
			},
		}),
	]),
	fold("a-clear-cut-hides-what-is-above-and-starts-over", [...CUT, cut("c1", 13, "r2")]),
	fold("a-compact-cut-leaves-its-summary", [...CUT, cut("c1", 13, "r2", "above")]),
	fold("a-compaction-planned-before-a-cut-is-skipped-after-it", [...CUT, cut("c1", 13, "r2"), ...LATE]),
	fold("undoing-the-cut-brings-that-compaction-back", [
		...CUT,
		cut("c1", 13, "r2"),
		...LATE,
		{ kind: "uncut", cut: "c1" },
	]),
	fold("a-later-cut-hides-more-and-its-undo-returns-to-the-earlier", [...STACKED, { kind: "uncut", cut: "c2" }]),
	fold("a-later-cut-hides-more", STACKED),
	fold("a-cut-made-while-a-wider-one-was-voided-yields-to-it-on-redo", [
		...ran(1, 1),
		...ran(2, 5),
		...ran(3, 10),
		...opened(4, 15),
		settled("r4", 16),
		cut("c1", 20, "r3", "wide"),
		rewind("w1", 21, "m3", "r3", "r4"),
		cut("c2", 22, "r2", "narrow"),
		{ kind: "redo", rewind: "w1" },
	]),
	fold("a-rewind-across-a-cut-voids-it", [...CROSSED, rewind("w1", 21, "m2", "r2", "r3")]),
	fold("a-redo-restores-the-cut", [...CROSSED, rewind("w1", 21, "m2", "r2", "r3"), { kind: "redo", rewind: "w1" }]),
	fold("a-rewind-of-a-later-run-leaves-the-summary-and-its-reads", [
		...SUMMED,
		...ran(4, 20),
		rewind("w1", 30, "m4", "r4"),
	]),
	fold("a-rewind-returns-to-the-summary-before", REPLACED),
	fold("a-redo-returns-to-the-later-summary", [...REPLACED, { kind: "redo", rewind: "w1" }]),
	fold("calls-thoughts-and-text-keep-their-order-in-a-step", [
		...opened(1, 1),
		step("r1", "s1", 2, [THOUGHT, call(2), text("reading"), THOUGHT, call(0)]),
		result("r1", "s1", 0),
		result("r1", "s1", 2),
	]),
	fold("damaged-and-unknown-rows-stay-out", [], { thread: DAMAGED_STEP }),
	fold("a-run-from-a-cli-session-sends-its-calls-as-calls", IMPORTED),
];
