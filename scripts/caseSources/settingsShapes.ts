// Settings shape round-trip cases.

import type { CaseSource } from "../caseAdapter";

const settings = (shape: string, texts: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `settings-${shape}`,
	input: { set: "settings", shape, texts: texts.map((text) => JSON.stringify(text)) },
});

const via = { entry: "e1", label: "Main" };
const option = { key: "model-a", label: "Model A", via, facts: "$1 / $2", efforts: ["low"] };
const tableRow = {
	key: "model-a",
	display: "vendor/model-a",
	label: "Model A",
	shown: true,
	status: "ok",
	tools: true,
	schema: true,
	reasoning: false,
	cache: "none",
};
const record = {
	checks: { toolPlus: "pass", recovery: "fail", reasoning: "n/a", schema: "pass" },
	cache: "explicit",
	cost: 0.01,
	date: "2026-01-02",
	verdict: { kind: "failed", gate: "recovery" },
	added: false,
	estimated: false,
};
const state = { done: 0, passed: 0 };
const test = {
	entry: "e1",
	model: "openrouter:acme/model-b",
	label: "Model B",
	checks: {
		toolPlus: { done: 3, passed: 3, verdict: "pass" },
		recovery: state,
		reasoning: state,
		schema: state,
		cache: state,
	},
	current: "recovery",
	spent: 0.01,
	estimated: true,
};
const snapshot = {
	providers: [{ id: "e1", kind: "openrouter", label: "Main", status: { kind: "ok" } }],
	kinds: [{ kind: "openrouter", label: "OpenRouter", field: "key" }],
	models: {
		uses: [{ use: "chat", options: [option], pick: { picked: "model-a", marked: false } }],
		table: [{ label: "Hosted", rows: [tableRow] }],
	},
	records: { e1: { "openrouter:acme/model-b": record } },
	zdrOnly: true,
	test,
};
const browsed = {
	id: "openrouter:acme/model-b",
	display: "acme/model-b",
	label: "Model B",
	curated: false,
	description: "",
	inputs: ["text"],
	outputs: ["text"],
	parameters: [],
	price: "free",
	tools: "ok",
};

export const settingsShapeCases: CaseSource[] = [
	settings("RecordView", [record, { ...record, date: "2026" }, { ...record, estimated: undefined }]),
	settings("TestView", [
		test,
		...[
			{ kind: "tested", verdict: { kind: "passed" } },
			{ kind: "cancelled" },
			{ kind: "unavailable", status: "retired" },
			{ kind: "refused", code: "badRecord" },
			{ kind: "error", message: "left out" },
			{ kind: "other" },
		].map((outcome) => ({ ...test, free: true, outcome })),
		{ ...test, checks: { ...test.checks, cache: { done: -1, passed: 0 } } },
	]),
	settings("SettingsSnapshot", [
		snapshot,
		{ ...snapshot, models: null, test: null },
		{ ...snapshot, models: undefined },
	]),
	settings("PageMessage", [
		{ type: "hello", version: "0.1.0" },
		{ type: "cancel", id: "1" },
		{ type: "addProvider", id: "1", fields: { kind: "openrouter", label: "", secret: "made-up" } },
		{ type: "editUrl", id: "1", entry: "e1", url: "http://127.0.0.1:1234" },
		{ type: "editKey", id: "1", entry: "e1", secret: "made-up" },
		{ type: "extraUsage", id: "1", entry: "e1", on: true },
		{ type: "removeProvider", id: "1", entry: "e1" },
		{ type: "reorderProviders", id: "1", entries: ["e2", "e1"] },
		{ type: "balance", id: "1", entry: "e1" },
		{ type: "exportProviders", id: "1" },
		{ type: "importProviders", id: "1", file: "{}" },
		{ type: "browse", id: "1" },
		{ type: "detail", id: "1", entry: "e1", model: "model-a" },
		{ type: "test", id: "1", entry: "e1", model: "model-a" },
		{ type: "cancelTest", id: "1" },
		{ type: "clearTest", id: "1" },
		{ type: "usage", id: "1", ask: { feature: "chat", model: null, entry: null, failures: false } },
		{ type: "pick", id: "1", use: "chat", model: "model-a" },
		{ type: "effort", id: "1", use: "chat", effort: "low" },
		{ type: "addModel", id: "1", entry: "e1", model: "model-a" },
		{ type: "removeModel", id: "1", entry: "e1", model: "model-a" },
		{ type: "showModel", id: "1", model: "model-a", shown: false },
		{ type: "zdrOnly", id: "1", on: false },
		{ type: "zdrOnly", id: "1", on: false, secret: "left out" },
		{ type: "zdrOnly", id: "", on: false },
		{ type: "zdrOnly", on: false },
		{ type: "other", id: "1" },
	]),
	settings("HostMessage", [
		{ type: "hello", version: "0.1.0" },
		{ type: "snapshot", snapshot },
		{ type: "done", id: "1" },
		{ type: "refused", id: "1", code: "rejected", message: "left out" },
		{ type: "refused", id: "1", code: "other" },
		{ type: "failed", id: "1", code: "error" },
		{ type: "exportProviders", id: "1", file: "{}" },
		{ type: "browse", id: "1", entry: "e1", models: [browsed] },
		{ type: "detail", id: "1", detail: {} },
		{ type: "usage", id: "1", usage: { features: [], feature: "chat", rows: [], open: null } },
	]),
];
