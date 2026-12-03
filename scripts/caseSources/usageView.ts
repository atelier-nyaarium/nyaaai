// Usage view and text cases.

import type { UsageAsk, UsageRecord } from "@nyaaai/contract/shapes/usage";
import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Interfaces & Types

interface NameRow {
	model: string;
	key: string;
	label?: string;
	display: string;
}

type Row = Partial<UsageRecord>;

////////////////////////////////
//  Constants

const A = "vendor/model-a";
const B = "vendor/model-b";

const NAMES: NameRow[] = [{ model: A, key: A, label: "Model A", display: A }];

const CLOSED: UsageAsk = { feature: "chat", model: null, entry: null, failures: false };

/** Output, caller's stop, a failure and stats in one feature. */
const MIXED: Row[] = [
	{ stats: { latencyMs: 1200, generationMs: 1000, cost: 0.0002, provider: "Lab" }, finish: "stop" },
	{ ms: 1800 },
	{ failure: "timedOut", cost: 0 },
	{ cancelled: true, out: 0 },
	{ model: B, failure: "schemaMismatch" },
	{ feature: "analysis", lane: "title", first: 300, ms: 2300, out: 200 },
];

////////////////////////////////
//  Functions & Helpers

/** Newest first, as a log answers them. */
const recordsOf = (rows: Row[]): UsageRecord[] =>
	rows.map((row, at) => ({
		id: `call-${at + 1}`,
		at: 1794528000000 - at * 1000,
		feature: "chat",
		model: A,
		ms: 1400,
		// A failed call counts no tokens.
		...(row.failure === undefined ? { in: 500, out: 50 } : {}),
		cost: 0.0001,
		...row,
	}));

const view = (name: string, rows: Row[], ask: Partial<UsageAsk> = {}, names: NameRow[] = NAMES): CaseSource => ({
	kind: "usage.view",
	name,
	input: { records: recordsOf(rows), ask: { ...CLOSED, ...ask }, names },
});

////////////////////////////////
//  Cases

export const usageViewCases: CaseSource[] = [
	view("no-records", []),
	view("a-feature-with-no-records", [{ feature: "analysis" }], { feature: "wand", model: A }),
	view("the-models-of-a-feature", MIXED),
	view("an-open-row", MIXED, { model: A }),
	view("an-open-row-filtered-to-failures", MIXED, { model: A, failures: true }),
	view("an-open-row-with-no-failure-to-list", [{}], { model: A, failures: true }),
	view("an-open-row-that-has-no-requests", MIXED, { model: A, entry: "e1" }),
	view(
		"at-most-a-hundred-requests-are-listed",
		[{ failure: "idle" }, ...Array.from({ length: 101 }, (): Row => ({}))],
		{ model: A },
	),
	view("estimated", [
		{ entry: "e1", estimated: true },
		{ entry: "e1" },
		// The stats hold the real cost.
		{ entry: "e2", estimated: true, stats: { cost: 0.0004 } },
		{ entry: "e2", estimated: true, stats: { cost: 0 } },
		{ entry: "e3", estimated: true, stats: { provider: "Lab" } },
	]),
	view("unpriced-and-mixed", [
		{ entry: "unpriced", cost: 0, unpriced: true },
		{ entry: "unpriced", cost: 0, unpriced: true },
		{ entry: "mixed", cost: 0, unpriced: true },
		{ entry: "mixed", cost: 0.0003 },
		{ entry: "stats-price-it", cost: 0, unpriced: true, stats: { cost: 0.04 } },
		{ entry: "free", cost: 0 },
	]),
	view(
		"a-row-per-entry-named-by-its-newest-label",
		[
			{ entry: "e1" },
			{ entry: "e1", label: "Team" },
			{ entry: "e1", label: "Old name" },
			{ entry: "e2", label: "Home" },
			{ entry: "gone" },
			{},
		],
		{ model: A, entry: "e1" },
	),
	view(
		"two-spellings-of-one-model",
		[{ model: "old:a" }, { model: A }, { model: "old:a", failure: "idle" }],
		{ model: "old:a" },
		[
			{ model: "old:a", key: A, display: "model-a" },
			{ model: A, key: A, display: "model-a" },
		],
	),
	view(
		"unknown-features-in-first-seen-order",
		[
			{ feature: "later" },
			{ feature: "sooner" },
			{ feature: "tester" },
			{ feature: "later" },
			{ feature: "__proto__" },
		],
		{ feature: "later" },
	),
	view(
		"a-tie-in-every-sort",
		[
			{ model: "m1", entry: "e1", label: "Same" },
			{ model: "m2", entry: "e2", label: "Same" },
			{ model: "m3", entry: "e2", label: "Same" },
			{ model: "m4", entry: "e3", label: "\u{e9}t\u{e9}" },
			{ model: "m4", entry: "e4", label: "zoo" },
			{ model: "m4", entry: "e5", label: "Zoo" },
			{ model: "m4" },
			{ model: "m5", failure: "idle" },
			{ model: "m5", failure: "empty" },
			{ model: "m5", failure: "Empty" },
			{ model: "m5", failure: "idle" },
			{ model: "m5", failure: "empty" },
		],
		{},
		[
			{ model: "m1", key: "m1", label: "lower", display: "m1" },
			{ model: "m2", key: "m2", label: "Upper", display: "m2" },
			{ model: "m3", key: "m3", label: "Upper", display: "m3" },
			{ model: "m4", key: "m4", label: "Upper", display: "m4" },
		],
	),
	view(
		"timings",
		[
			// Streamed: past the provider's latency.
			{ first: 400, ms: 2400, out: 100, stats: { latencyMs: 250, generationMs: 1600 } },
			// Never below zero.
			{ first: 100, ms: 1100, out: 100, stats: { latencyMs: 250 } },
			{ first: 100, ms: 1100, out: 100, stats: { generationMs: 900 } },
			// Whole: past the provider's generation, else its latency.
			{ ms: 1500, stats: { latencyMs: 250, generationMs: 1200 } },
			{ ms: 1500, stats: { latencyMs: 250 } },
			{ ms: 1500, stats: {} },
			// No speed.
			{ ms: 1500, out: 0 },
			{ ms: 0 },
			{ first: 500, ms: 500 },
			{ ms: 1500, stats: { out: 0 } },
		],
		{ model: A },
	),
	view(
		"what-ended-a-request",
		[
			{ failure: "503", cancelled: true, finish: "stop" },
			{ cancelled: true, finish: "stop" },
			{ finish: "stop", stats: { finish: "length", provider: "Lab", in: 7, out: 3 }, provider: "Other" },
			{ finish: "stop", provider: "Other", lane: "title", app: "~/work/app/" },
			{},
		],
		{ model: A },
	),
	view("only-abandoned-requests", [{ cancelled: true }, { cancelled: true }]),
	view("an-abandoned-request-that-failed-is-judged", [{ failure: "503", cancelled: true }, { failure: "503" }, {}]),
	{
		kind: "usage.text",
		name: "amounts",
		input: {
			usd: [0, 0.004, 0.005, 1.005, 12, 1234567.891],
			spent: [
				{ usd: null, estimated: true },
				{ usd: 0, estimated: false },
				{ usd: 0, estimated: true },
				{ usd: 0.00001, estimated: false },
				{ usd: 0.0042, estimated: true },
				{ usd: 0.00999, estimated: false },
				{ usd: 0.01, estimated: false },
				{ usd: 2.5, estimated: true },
			],
			cost: [
				{ usd: 0, estimated: false },
				{ usd: 0.0004, estimated: false },
				{ usd: 0.0125, estimated: true },
				{ usd: 3, estimated: false },
			],
			tokens: [0, 999, 1000, 1499, 1500, 2500, 999_499, 999_500, 1_000_000, 1_234_567, 1_500_000, 12_000_000],
			durations: [null, 0, 0.5, 999, 999.5, 1000, 1049, 1050, 61_250],
			speeds: [null, 0, 0.4, 41.5, 1200],
			failures: [],
			failed: [],
			features: [],
		},
	},
	{
		kind: "usage.text",
		name: "failures-and-features",
		input: {
			usd: [],
			spent: [],
			cost: [],
			tokens: [],
			durations: [],
			speeds: [],
			failures: [
				"timedOut",
				"schemaMismatch",
				"overloaded",
				"providerOverloaded",
				"keyMissing",
				"keyRejected",
				"spendLimit",
				"refused",
				"noZdrHost",
				"modelRetired",
				"badRequest",
				"idle",
				"network",
				"truncated",
				"empty",
				"stream",
				"error",
				"somethingElse",
				"toString",
				"503",
				"0",
				"5o3",
				"-1",
				"\u{665}",
				"",
			],
			failed: [
				{ failed: 0, rate: 0, reason: null },
				{ failed: 1, rate: 1 / 3, reason: "timedOut" },
				{ failed: 2, rate: 1, reason: "429" },
				{ failed: 1, rate: 0.0004, reason: "somethingElse" },
				{ failed: 1, rate: 0.5, reason: null },
			],
			features: ["chat", "analysis", "wand", "tester", "later", "toString", ""],
		},
	},
];
