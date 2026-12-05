// One case per entry kind per reader, from the kind table's keys. Run with bun scripts/cases.ts.

import { KIND_RULES, type Kind } from "@nyaaai/agentic/thread/kindRules";
import type { Entry, Thread } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import { NO_COVER, PRODUCER, read, rewind, runs, said, started, step, summary, text } from "./threadKit";

////////////////////////////////
//  Interfaces & Types

type Sampled = Kind | typeof RAW;

////////////////////////////////
//  Constants

const RAW = "raw";

const SPEND = { tokens: { input: 1, output: 2 }, cost: { usd: 0.5, estimated: false } };

const FRONT = { front: "front-a", fixed: "fixed-a", history: "history-a", lifetimeMs: 300_000 };

/** A settled run: its message and one step. */
const BASE: Thread = {
	version: 2,
	id: "t1",
	title: "",
	createdAt: 0,
	lastActivity: 1,
	runs: [{ id: "r1", startedAt: 1, settledAt: 4, end: "done" }],
	entries: [
		{ kind: "message", id: "m1", at: 1, runId: "r1", text: "m1", startsRun: true },
		{ kind: "step", id: "st1", at: 2, runId: "r1", producer: PRODUCER, parts: [text("st1")] },
	],
};

/** Shown below the last row of `r1` that does not trail. */
const BELOW: Entry = { kind: "summary", id: "b", at: 9, text: "b", covers: runs("r1") };

const head = { id: "k", at: 5 };
const inRun = { ...head, runId: "r1" };

/** Each kind as stored, after what it needs. */
const SAMPLES: { [K in Kind]: Entry[] } = {
	message: [{ kind: "message", ...head, text: "k" }],
	step: [{ kind: "step", ...inRun, producer: PRODUCER, parts: [text("k")], ...SPEND }],
	usage: [{ kind: "usage", ...inRun, ...SPEND }],
	turnEnd: [{ kind: "turnEnd", ...inRun, outcome: "parked", question: "Which one?" }],
	notice: [{ kind: "notice", ...inRun, notice: { kind: "noModel" } }],
	skipped: [{ kind: "skipped", ...inRun, entry: "main", label: "Main", reason: "keyMissing" }],
	summary: [{ kind: "summary", ...head, text: "k", covers: runs("r1"), ...SPEND }],
	rotation: [
		{
			kind: "rotation",
			...inRun,
			covers: { ...NO_COVER, steps: [{ runId: "r1", stepId: "st1" }], affectedRuns: ["r1"] },
		},
	],
	restoredRead: [
		{ kind: "summary", id: "s", at: 4, text: "s", covers: NO_COVER },
		{ kind: "restoredRead", at: 5, summary: "s", ...read("k") },
	],
	rewind: [{ kind: "rewind", ...head, entry: "m1", runs: ["r1"] }],
	frontSent: [{ kind: "frontSent", ...inRun, ...FRONT }],
	custom: [{ kind: "custom", ...inRun, owner: "host", payload: { a: 1 } }],
	damaged: [{ kind: "damaged", value: { kind: "usage", ...inRun, tokens: 3 } }],
};

/** An event of the kind, naming the settled run. */
const LANDING: { [K in Kind]: ThreadEvent | undefined } = {
	message: said("k2", 6),
	step: step("r1", "k2", 6),
	usage: { kind: "usage", id: "k2", runId: "r1", at: 6, purpose: "title", ...SPEND },
	turnEnd: { kind: "turnEnd", id: "k2", runId: "r1", at: 6, outcome: "done" },
	notice: { kind: "notice", id: "k2", runId: "r1", at: 6, notice: { kind: "noModel" } },
	skipped: { kind: "skipped", id: "k2", runId: "r1", at: 6, entry: "main", label: "Main", reason: "keyMissing" },
	summary: summary("k2", "r1", 6),
	rotation: { kind: "rotation", id: "k2", runId: "r1", at: 6, covers: NO_COVER },
	// Lands with its summary.
	restoredRead: undefined,
	rewind: undefined,
	frontSent: { kind: "frontSent", id: "k2", runId: "r1", at: 6, ...FRONT },
	custom: { kind: "custom", id: "k2", runId: "r1", at: 6, owner: "host", payload: 2 },
	damaged: undefined,
};

const KINDS: Sampled[] = [...(Object.keys(KIND_RULES) as Kind[]), RAW];

////////////////////////////////
//  Functions & Helpers

const samples = (kind: Sampled): Entry[] =>
	kind === RAW ? [{ kind: "voiceNote", ...inRun, clip: "a.ogg" }] : SAMPLES[kind];

/** Stored with no `at`, so it reads as damaged. */
const damagedForm = (kind: Sampled): Entry => ({
	kind: "damaged",
	value: { kind: kind === RAW ? "voiceNote" : kind, id: "d", runId: "r1" },
});

const holding = (kind: Sampled, more: Entry[] = []): Thread => ({
	...BASE,
	entries: [...BASE.entries, ...samples(kind), ...more],
});

const landing = (kind: Sampled): ThreadEvent[] => {
	const event = kind === RAW ? undefined : LANDING[kind];
	return event === undefined ? [] : [event];
};

function kindCases(kind: Sampled): CaseSource[] {
	const name = `kind-${kind}`;
	const at = (reader: string, input: object, suffix = ""): CaseSource => ({
		kind: `thread.${reader}`,
		name: `${name}${suffix}`,
		input,
	});
	return [
		at("apply", {
			thread: holding(kind, [damagedForm(kind)]),
			events: [
				{ kind: "slots", on: { kind: "entry", id: "k" }, name: "n", value: 1 },
				...landing(kind),
				started("r2", 7),
			],
		}),
		at("apply", { thread: holding(kind), events: [rewind("rw", 7, "m1", "r1"), said("m2", 8)] }, "-pruned"),
		at("fold", { thread: holding(kind), events: [] }),
		at("branch", { thread: holding(kind), events: [], rows: ["st1", "k"] }),
		at("handoff", { thread: holding(kind), events: [] }),
		at("shown", { thread: holding(kind, [BELOW]), events: [] }),
	];
}

////////////////////////////////
//  Cases

export const threadKindCases: CaseSource[] = KINDS.flatMap(kindCases);
