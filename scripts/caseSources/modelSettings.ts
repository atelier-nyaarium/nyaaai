// Model settings cases: picks, the table, edits and their texts.

import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Fixtures

const ROUTER = { id: "or1", kind: "openrouter", label: "Main" };

const SPARE = { id: "or2", kind: "openrouter", label: "Spare" };

const DESK = { id: "box1", kind: "ollama", label: "Desk" };

const ENTRIES = [ROUTER, SPARE, DESK];

const LUNA = "openai/gpt-6-luna";

const LUNA_FAMILY = "openai/gpt-*-luna";

const KIMI = "moonshotai/kimi-k3";

const SONNET = "anthropic/claude-sonnet-5.5";

/** Added by both hosted entries. */
const SHARED = "openrouter:acme/shared-1";

/** Passed once, then removed. */
const REMOVED = "openrouter:acme/removed-1";

const FAILED = "openrouter:acme/failed-1";

const FRESH = "openrouter:acme/fresh-1";

const TAG = "local:box1/acme:7b";

const GONE = "local:box1/gone:1b";

const VIA = { entry: "or1", label: "Main" };

const ON_DESK = { entry: "box1", label: "Desk" };

const price = (prompt: number, completion: number) => ({
	prompt: [prompt, prompt * 2],
	completion: [completion, completion * 2],
	tiers: [],
});

/** A passing record; `checks` replaces some. */
const record = (label: string, checks: object = {}, extra: object = {}) => ({
	label,
	date: "2026-01-02",
	cost: 0.02,
	checks: { toolPlus: "pass", recovery: "pass", reasoning: "n/a", schema: "pass", ...checks },
	reasoning: false,
	cache: "explicit",
	verifiedPrice: { prompt: 1, completion: 2 },
	...extra,
});

const RAW = {
	records: {
		or1: {
			[SHARED]: record("Shared"),
			[REMOVED]: record("Removed"),
			[FAILED]: record("Failed", { recovery: "fail" }, { estimated: true }),
		},
		or2: { [SHARED]: record("Shared"), broken: { label: 1 } },
		box1: { [TAG]: record("Acme 7B", { schema: "fail" }, { cache: "none" }) },
	},
	added: { or1: [SHARED], or2: [SHARED], box1: [TAG] },
	hidden: [LUNA_FAMILY, SHARED],
};

const SEEN = [
	{ key: LUNA, status: "ok", via: VIA, price: price(0.1, 0.4), promptLimit: 400_000, efforts: ["low", "high"] },
	{ key: SONNET, status: "ok", via: VIA, price: price(3, 15), promptLimit: 1_000_000, efforts: ["low", "xhigh"] },
	{ key: KIMI, status: "noZdrHost" },
	{ key: SHARED, status: "ok", via: VIA, price: "unknown" },
	{ key: REMOVED, status: "ok", via: VIA },
	{ key: TAG, status: "ok", via: ON_DESK, price: "free", promptLimit: 8192 },
];

const WAITING = { done: 0, passed: 0 };

/** A test that runs, as a host holds it. */
const RUNNING = {
	entry: "or1",
	model: FRESH,
	label: "Fresh",
	checks: { toolPlus: WAITING, recovery: WAITING, reasoning: WAITING, schema: WAITING, cache: WAITING },
	current: "toolPlus",
	spent: 0.01,
	estimated: false,
};

////////////////////////////////
//  Helpers

const source =
	(kind: string) =>
	(name: string, input: object): CaseSource => ({ kind: `registry.${kind}`, name, input });

const picks = (name: string, use: unknown, stored: object[], seen: object[] = SEEN): CaseSource =>
	source("modelPicks")(name, { raw: RAW, entries: ENTRIES, use, seen, picks: stored });

const edits = (name: string, steps: object[], over: object = {}): CaseSource =>
	source("modelEdits")(name, {
		raw: RAW,
		entries: ENTRIES,
		use: "compaction",
		seen: SEEN,
		pick: { key: SONNET, effort: "low" },
		zdrOnly: true,
		edits: steps,
		...over,
	});

const snapshot = (name: string, uses: object[] | null, over: object = {}): CaseSource =>
	source("settingsSnapshot")(name, {
		raw: RAW,
		entries: ENTRIES,
		uses,
		host: {
			providers: ENTRIES.map((entry) => ({ ...entry, status: { kind: "ok" } })),
			kinds: [{ kind: "ollama", label: "Ollama", field: "url" }],
			zdrOnly: true,
			test: null,
			...over,
		},
	});

const about = (code: string, held: object = {}) => ({ code, about: held });

////////////////////////////////
//  Cases

export const modelSettingsCases: CaseSource[] = [
	picks("hidden-left-out", "chat", [
		{ key: SONNET, effort: "high" },
		{ key: LUNA, effort: "high" },
		{ key: TAG, effort: "high" },
		{ key: GONE },
	]),
	picks("schema-only", "compaction", [
		{ key: LUNA, effort: "max" },
		{ key: SONNET },
		{ key: KIMI, effort: "low" },
		{ key: TAG },
		{ key: "" },
	]),
	picks("nothing-served", "chat", [{ key: SONNET, effort: "low" }, { key: TAG }], []),
	source("modelTable")("groups-and-records", {
		raw: RAW,
		entries: ENTRIES,
		seen: [
			...SEEN,
			{ key: "x-ai/grok-4.7", status: "ok", dataKept: true, cache: "explicit" },
			{ key: "anthropic/claude-opus-5.5", status: "ok", hosts: ["acme"], dataKept: true },
		],
	}),
	source("modelTable")("no-catalog", { raw: RAW, entries: [DESK], seen: [] }),
	snapshot("loaded", [
		{ use: "compaction", seen: SEEN.slice(0, 2), stored: { key: KIMI, effort: "low" } },
		{ use: "chat", seen: SEEN, stored: { key: SONNET, effort: "xhigh" } },
	]),
	snapshot("no-use-hides", [{ use: "compaction", seen: SEEN, stored: { key: LUNA } }], { test: RUNNING }),
	snapshot("not-loaded", null),
	edits("picks", [
		{ kind: "pick", key: KIMI },
		{ kind: "pick", key: SONNET },
		{ kind: "effort", effort: "low" },
		{ kind: "effort", effort: "high" },
		{ kind: "effort", effort: "most" },
		{ kind: "pick", key: LUNA },
		{ kind: "effort", effort: "high" },
		{ kind: "zdrOnly", on: true },
		{ kind: "zdrOnly", on: false },
	]),
	edits("hide-and-show", [
		{ kind: "shown", key: SONNET, shown: true },
		{ kind: "shown", key: SONNET, shown: false },
		{ kind: "shown", key: KIMI, shown: false },
		{ kind: "shown", key: LUNA, shown: true },
		{ kind: "shown", key: SHARED, shown: true },
		{ kind: "shown", key: TAG, shown: false },
		{ kind: "shown", key: REMOVED, shown: false },
		{ kind: "shown", key: GONE, shown: false },
	]),
	edits("add-and-remove", [
		{ kind: "add", entry: "or1", key: SHARED },
		{ kind: "add", entry: "or1", key: FAILED },
		{ kind: "add", entry: "or1", key: LUNA },
		{ kind: "add", entry: "or2", key: REMOVED },
		{ kind: "add", entry: "or9", key: REMOVED },
		{ kind: "add", entry: "or1", key: REMOVED },
		{ kind: "remove", entry: "or2", key: REMOVED },
		{ kind: "remove", entry: "or9", key: SHARED },
		{ kind: "remove", entry: "or1", key: SHARED },
		{ kind: "remove", entry: "or2", key: SHARED },
		{ kind: "remove", entry: "or2", key: SHARED },
	]),
	edits("records", [
		{ kind: "record", entry: "or1", key: FRESH, label: "Fresh", toolPlus: "fail" },
		{ kind: "record", entry: "or1", key: FRESH, label: " Fresh ", toolPlus: "pass" },
		{ kind: "record", entry: "or1", key: FRESH, label: "Again", toolPlus: "pass" },
		{ kind: "record", entry: "or1", key: FRESH, label: " ", toolPlus: "pass" },
		{ kind: "record", entry: "or9", key: FRESH, label: "Fresh", toolPlus: "pass" },
		{ kind: "record", entry: "or1", key: LUNA, label: "Luna", toolPlus: "pass" },
		{ kind: "record", entry: "or1", key: `openrouter:${LUNA}`, label: "Luna", toolPlus: "pass" },
		{ kind: "record", entry: "box1", key: FRESH, label: "Fresh", toolPlus: "pass" },
		{ kind: "record", entry: "or1", key: GONE, label: "Gone", toolPlus: "pass" },
		{ kind: "record", entry: "box1", key: GONE, label: "Gone", toolPlus: "pass" },
	]),
	source("testRefusals")("models-and-keys", {
		raw: RAW,
		entry: "or1",
		models: [
			null,
			{ id: FRESH, curated: false, tools: "ok" },
			{ id: FRESH, curated: true, tools: "ok" },
			{ id: FRESH, curated: false, tools: "none" },
			{ id: FRESH, curated: false, tools: "noZdrHost" },
			{ id: FAILED, curated: false, tools: "ok" },
			{ id: FAILED, curated: false, tools: "ok", retestable: true },
			{ id: REMOVED, curated: false, tools: "ok", retestable: true },
		],
		reaches: ["ok", "keyMissing", "keyRejected", "unreachable"],
	}),
	source("settingsText")("texts", {
		refusals: [
			...["key", "url"].flatMap((field) =>
				["invalid", "rejected", "unreachable"].map((code) => about(code, { provider: "Main", field })),
			),
			...["invalid", "rejected", "unreachable", "noKey", "keyUnread", "notOffered"].map((code) => about(code)),
			...["unreachable", "noKey", "keyUnread"].map((code) => about(code, { provider: "Main" })),
			about("notOffered", { list: "Chat" }),
			...[
				"insecure",
				"changed",
				"missing",
				"noEffort",
				"notInTable",
				"notAdded",
				"notPassed",
				"notRecordable",
				"badRecord",
				"testRunning",
				"noLister",
				"untestable",
				"noTools",
				"noZdrHost",
			].map((code) => about(code)),
		],
		views: [
			...["ok", "retired", "noZdrHost", "noTools", "unknown"].map((status) => ({ status })),
			{ status: "unknown", dataKept: true },
		],
	}),
];
