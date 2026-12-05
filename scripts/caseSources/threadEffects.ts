// Thread effects cases. Run with bun scripts/cases.ts.

import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import { call, compacted, NO_COVER, opened, read, result, rewind, settled, step, summary } from "./threadKit";

////////////////////////////////
//  Helpers

const effects = (name: string, events: ThreadEvent[]): CaseSource => ({
	kind: "thread.effects",
	name: `effects-${name}`,
	input: { events },
});

/** Exceeds the placeholder. */
const LONG = "x".repeat(120);

const seen = (file: string, from: number, to: number, rest: object = {}): CallEffect => ({
	kind: "read",
	file,
	from,
	to,
	...rest,
});

const whole = (file: string, hash: string, rest: object = {}): CallEffect =>
	seen(file, 1, 99, { whole: true, hash, ...rest });

const wrote = (files: string[], rest: object = {}): CallEffect => ({ kind: "written", files, ...rest });

const acts = (n: number, at: number, list: (CallEffect | { effect: CallEffect; text?: string; isError?: boolean })[]) =>
	list.flatMap((item, index): ThreadEvent[] => {
		const { effect, text = LONG, isError = false } = "effect" in item ? item : { effect: item };
		const id = `${n}${"abcdefghijkl"[index]}`;
		return [
			step(`r${n}`, id, at + index, [call(0)]),
			result(`r${n}`, id, 0, { effect, status: isError ? "failed" : "ok", result: { text, isError } }),
		];
	});

const NEWEST: ThreadEvent[] = [
	...opened(1, 1),
	...acts(1, 2, [seen("f", 1, 10)]),
	step("r1", "z", 9, [call(0), call(1, "write")]),
	result("r1", "z", 0, { effect: seen("f", 1, 10), result: { text: LONG, isError: false } }),
	result("r1", "z", 1, { effect: wrote(["f"]) }),
];

const TWO_RUNS: ThreadEvent[] = [
	...opened(1, 1),
	...acts(1, 2, [whole("f", "f1")]),
	settled("r1", 5),
	...opened(2, 10),
	...acts(2, 11, [whole("g", "g1")]),
	settled("r2", 15),
];

////////////////////////////////
//  Cases

export const effectCases: CaseSource[] = [
	effects("a-read-is-stale-once-its-file-is-written-or-read-wider", [
		...opened(1, 1),
		...acts(1, 2, [
			seen("f", 1, 10),
			seen("f", 1, 50),
			seen("g", 1, 10),
			wrote(["g"]),
			seen("f", 20, 30),
			{ effect: seen("h", 1, 5), text: "short" },
			seen("h", 1, 9),
			seen("k", 1, 5),
			{ effect: wrote(["k"]), isError: true },
			{ effect: seen("k", 1, 9), isError: true },
			{ kind: "resource", key: "symbol:a" },
		]),
		settled("r1", 20),
	]),
	effects("the-newest-step-of-the-working-run-is-not-stale", NEWEST),
	effects("a-settled-runs-newest-step-is", [...NEWEST, settled("r1", 20)]),
	effects("one-path-in-two-scopes-is-two-files", [
		...opened(1, 1),
		...acts(1, 2, [whole("f", "f1"), whole("f", "f2", { scope: "p" }), wrote(["f"], { scope: "p" })]),
		settled("r1", 20),
	]),
	effects("a-file-is-whole-until-its-hash-changes", [
		...opened(1, 1),
		...acts(1, 2, [
			seen("f", 1, 10, { hash: "f1" }),
			whole("f", "f1"),
			seen("f", 1, 5, { hash: "f1" }),
			whole("g", "g1"),
			seen("g", 1, 5, { hash: "g2" }),
			whole("k", "k1"),
			seen("k", 1, 5),
			{ effect: whole("m", "m1"), isError: true },
		]),
		settled("r1", 20),
	]),
	effects("pages-of-one-hash-through-the-end-make-a-file-whole", [
		...opened(1, 1),
		...acts(1, 2, [
			seen("f", 11, 20, { hash: "f1", end: true }),
			seen("f", 1, 12, { hash: "f1" }),
			seen("g", 1, 10, { hash: "g1" }),
			seen("g", 11, 20, { hash: "g2", end: true }),
			seen("k", 1, 10, { hash: "k1" }),
			seen("k", 12, 20, { hash: "k1", end: true }),
			seen("m", 1, 10, { hash: "m1" }),
			seen("m", 11, 20, { hash: "m1" }),
		]),
		settled("r1", 20),
	]),
	effects("a-failed-write-takes-out-of-view-what-a-write-left-there", [
		...opened(1, 1),
		...acts(1, 2, [
			whole("f", "f1"),
			whole("g", "g1"),
			wrote(["f", "g", "k"], { views: [{ file: "g", hash: "g2", whole: true }] }),
			{ effect: wrote(["g"]), isError: true },
		]),
		settled("r1", 20),
	]),
	effects("held-tags-merge-and-outlast-a-read-and-a-write", [
		...opened(1, 1),
		...acts(1, 2, [
			{ effect: { kind: "held", file: "f", tags: ["a"] }, isError: true },
			{ effect: { kind: "held", file: "f", tags: ["a", "b"] }, isError: true },
			whole("f", "f1"),
			{ effect: { kind: "held", file: "g", tags: ["c"], scope: "p" }, isError: true },
			whole("g", "g1", { scope: "p" }),
			wrote(["g"], { scope: "p" }),
		]),
		settled("r1", 20),
	]),
	effects("an-elided-result-leaves-the-view-and-a-restored-read-enters-it", [
		...opened(1, 1),
		...acts(1, 2, [whole("f", "f1"), whole("g", "g1"), wrote(["f"])]),
		summary("x1", "r1", 9, {
			covers: { ...NO_COVER, elided: ["1a/0"], affectedRuns: ["r1"] },
			restored: [
				{ ...read("d1"), effect: whole("z", "z1") },
				{ ...read("d2"), effect: whole("y", "y1"), isError: true },
				{ ...read("d3"), effect: { kind: "resource", key: "symbol:a" } },
			],
		}),
		settled("r1", 20),
	]),
	effects("a-rewound-run-leaves-the-view", [...TWO_RUNS, rewind("w1", 20, "m2", "r2")]),
	effects("a-covered-run-leaves-the-view", [...TWO_RUNS, compacted("x1", 20, "r1")]),
];
