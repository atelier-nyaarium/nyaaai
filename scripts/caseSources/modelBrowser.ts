// Model browser cases: search, a model's card and held details. Every value is made up.

import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Fixtures

const KEY = "openrouter:acme/rocket-1";

const LOCAL = "local:box1/acme:7b";

const price = (prompt: number[], completion: number[]) => ({ prompt, completion });

/** A hosted model that takes tools. */
const model = (extra: object = {}) => ({
	id: KEY,
	display: "acme/rocket-1",
	label: "Rocket 1",
	curated: false,
	description: "",
	context: 200_000,
	inputs: ["text", "image"],
	outputs: ["text"],
	parameters: ["tools"],
	price: price([1, 1], [2, 3.5]),
	tools: "ok",
	...extra,
});

/** A passing record, not added. */
const record = (extra: object = {}) => ({
	verdict: { kind: "passed" },
	added: false,
	checks: { toolPlus: "pass", recovery: "pass", reasoning: "n/a", schema: "fail" },
	cache: "explicit",
	cost: 0.0214,
	estimated: true,
	date: "2026-01-02",
	...extra,
});

const FAILED = {
	verdict: { kind: "failed", gate: "recovery" },
	checks: { toolPlus: "pass", recovery: "fail", reasoning: "n/a", schema: "pass" },
	cache: "none",
	estimated: false,
};

const IDLE = { done: 0, passed: 0 };

const WAITING = { toolPlus: IDLE, recovery: IDLE, reasoning: IDLE, schema: IDLE, cache: IDLE };

const HALFWAY = {
	...WAITING,
	toolPlus: { done: 3, passed: 3, verdict: "pass" },
	recovery: { done: 2, passed: 1 },
};

const DONE = {
	toolPlus: { done: 3, passed: 3, verdict: "pass" },
	recovery: { done: 3, passed: 1, verdict: "fail" },
	reasoning: { done: 1, passed: 0, verdict: "n/a" },
	schema: { done: 2, passed: 2, verdict: "pass" },
	cache: { done: 0, passed: 0, verdict: "n/a" },
};

const PASSED = { ...DONE, recovery: { done: 3, passed: 3, verdict: "pass" } };

const HOSTED = {
	hosts: [
		{ name: "Keeps", tag: "keeps", zdr: false },
		{ name: "One", tag: "one", zdr: true },
		{ name: "Two", tag: "two", zdr: true },
	],
};

const FULL = {
	maxOutput: 64_000,
	efforts: ["low", "high"],
	choice: ["auto", "none"],
	cache: "implicit",
	retention: { zdr: true, until: "2026-03-04" },
};

const BOX = { id: "box1", kind: "ollama", label: "Desk", url: "http://127.0.0.1:11434" };

const ROUTER = { id: "or1", kind: "openrouter", label: "Main" };

const MOVED = { ...BOX, url: "http://127.0.0.1:11435" };

////////////////////////////////
//  Functions & Helpers

const source = (kind: string, name: string, input: object): CaseSource => ({ kind: `browse.${kind}`, name, input });

const card = (name: string, held: object, input: object = {}) =>
	source("modelCard", name, { model: model(held), detail: null, testing: false, ...input });

/** A test of `model()`; with no outcome it runs. */
const test = (name: string, outcome: object | undefined, extra: object = {}, about: object = {}) =>
	source("testCard", name, {
		test: {
			entry: "or1",
			model: KEY,
			label: "Rocket 1",
			checks: DONE,
			spent: 0.0124,
			estimated: false,
			...(outcome === undefined ? {} : { outcome }),
			...extra,
		},
		...about,
	});

const details = (name: string, steps: object[]) =>
	source("modelDetails", name, {
		entries: [ROUTER, BOX],
		models: [model(), model({ id: LOCAL }), model({ id: "anthropic/claude-sonnet-5.5" })],
		steps,
	});

const read = (entry: string, key: string, maxOutput: number | null, extra: object = {}) => ({
	kind: "read",
	entry,
	key,
	detail: maxOutput === null ? null : { maxOutput },
	...extra,
});

////////////////////////////////
//  Cases

export const modelBrowserCases: CaseSource[] = [
	source("modelSearch", "queries-and-the-tools-filter", {
		models: [
			model(),
			model({ id: "openrouter:acme/plain", display: "acme/PLAIN", label: "\u{c9}clair", tools: "none" }),
			model({ id: "openrouter:other/kept", display: "other/kept", label: "Kept", tools: "noZdrHost" }),
		],
		searches: [
			{ query: "", tools: false },
			{ query: " ", tools: true },
			{ query: " ROCKET ", tools: true },
			{ query: "plain", tools: false },
			{ query: "acme/", tools: false },
			{ query: "\u{c9}CLAIR", tools: false },
			{ query: "\u{e9}clair", tools: false },
			{ query: "kept", tools: true },
		],
	}),
	card("untested-with-hosts", { family: "chat-completions" }, { detail: HOSTED }),
	card("every-fact", { family: "messages", inputs: [], price: price([0, 0], [0, 0]) }, { detail: FULL }),
	card("retained-and-no-efforts", {}, { detail: { efforts: [], retention: { zdr: false } } }),
	card("zero-retention-with-no-end", {}, { detail: { retention: { zdr: true } } }),
	card("tiny-cost", { price: price([0.001, 0.001], [0.002, 0.002]) }),
	card("unknown-cost", { price: "unknown" }),
	card("free-kind", { price: "free" }),
	card("another-test-runs", {}, { running: "Other 2" }),
	card("its-own-test-runs", {}, { testing: true, running: "Rocket 1" }),
	card("curated", { curated: true }),
	card("no-tools", { tools: "none" }),
	card("no-zero-retention-host", { tools: "noZdrHost" }),
	card("passed-and-added", {}, { record: record({ added: true }) }),
	card("passed-then-removed", {}, { record: record() }),
	card("failed-for-good", {}, { record: record(FAILED) }),
	card("failed-and-tests-again", { price: "free", retestable: true }, { record: record(FAILED) }),
	card("failed-and-lost-its-tools", { price: "free", retestable: true, tools: "none" }, { record: record(FAILED) }),
	test("test-runs", undefined, { checks: HALFWAY, current: "recovery" }),
	test("free-test-runs", undefined, { checks: WAITING, spent: 0, free: true }),
	test("test-passed", { kind: "tested", verdict: { kind: "passed" } }, { checks: PASSED, estimated: true }),
	test("test-failed", { kind: "tested", verdict: FAILED.verdict }),
	test("free-test-failed", { kind: "tested", verdict: FAILED.verdict }, { spent: 0, free: true }),
	test("test-cancelled", { kind: "cancelled" }, { checks: HALFWAY }),
	test("model-left-during-its-test", { kind: "unavailable", status: "retired" }, { checks: HALFWAY }),
	test("test-refused", { kind: "refused", code: "unreachable" }, { checks: WAITING }, { provider: "Main" }),
	test("test-refused-by-a-lost-provider", { kind: "refused", code: "unreachable" }, { checks: WAITING }),
	test("test-ended-by-an-error", { kind: "error" }, { checks: HALFWAY }),
	test("test-ended-by-an-error-with-a-reason", { kind: "error", reason: "Tool call failed." }, { checks: HALFWAY }),
	source("rowPrices", "ranges-free-and-unknown", {
		rows: [
			price([0.1, 0.1], [0.4, 0.4]),
			price([0.1, 0.12], [1, 2.345]),
			price([0, 0], [0, 0]),
			price([0, 0], [0, 1]),
			{ prompt: [0, 0] },
			{ completion: [2, 3] },
			{},
		],
	}),
	details("held-until-the-entry-changes", [
		read("box1", LOCAL, 1),
		read("or1", KEY, 2),
		read("box1", LOCAL, 3),
		{ kind: "rekey", entry: "box1" },
		{ kind: "list", entries: [{ ...BOX, label: "Renamed" }, ROUTER] },
		read("box1", LOCAL, 4),
		{ kind: "list", entries: [MOVED, ROUTER] },
		read("box1", LOCAL, 5),
		{ kind: "list", entries: [ROUTER] },
		{ kind: "list", entries: [ROUTER, MOVED] },
		read("box1", LOCAL, 6),
		read("or1", KEY, 7),
	]),
	details("a-late-answer-is-not-shown", [
		read("box1", LOCAL, 1, { meanwhile: [ROUTER, MOVED] }),
		read("box1", LOCAL, 2),
		read("or1", KEY, 3, { meanwhile: [MOVED] }),
	]),
	details("a-failed-read-retries", [read("or1", KEY, null), read("or1", KEY, 1), read("or1", KEY, 2)]),
	details("only-listed-models-are-asked", [
		read("or1", "openrouter:acme/unlisted", 1),
		read("or1", "anthropic/claude-sonnet-5.5", 1),
		read("or1", "", 1),
	]),
];
