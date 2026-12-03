// Provider settings cases: rows, list changes, edits and the file.

import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Fixtures

const ROUTER_LINE = { kind: "openrouter", field: "key", label: "OpenRouter" };

const GO_LINE = { kind: "opencode", plan: "go", field: "key", label: "OpenCode Go" };

const OLLAMA_LINE = { kind: "ollama", field: "url", url: "http://localhost:11434", label: "Ollama" };

const COMPATIBLE_LINE = { kind: "compatible", field: "url", optionalKey: true, label: "OpenAI-compatible" };

const LINES = [GO_LINE, ROUTER_LINE, OLLAMA_LINE, COMPATIBLE_LINE];

const OK = { kind: "ok" };

const REJECTED = { kind: "rejected" };

const UNREACHABLE = { kind: "unreachable" };

const STATES = [
	{ kind: "none" },
	{ kind: "checking" },
	{ kind: "ok", usage: 1 },
	REJECTED,
	UNREACHABLE,
	{ kind: "invalid" },
	{ kind: "foreign", for: "old.example" },
	{ kind: "insecure" },
];

const ROUTER = { id: "or1", kind: "openrouter", label: "Main" };

const GO = { id: "go1", kind: "opencode", label: "Daily", plan: "go" };

const PAYG = { id: "pay1", kind: "opencode", label: "Spare", plan: "payg" };

const OLLAMA = { id: "box1", kind: "ollama", label: "Desk" };

const HOST = { id: "host1", kind: "compatible", label: "Lab", url: "https://lab.example/v1" };

const OPEN = { id: "open1", kind: "compatible", label: "Open", url: "http://open.example/v1" };

////////////////////////////////
//  Helpers

const source =
	(kind: string) =>
	(name: string, input: unknown): CaseSource => ({ kind: `entry.${kind}`, name, input });

const row = source("row");

const edits = (
	name: string,
	input: { entries: unknown[]; keys?: Record<string, string>; states?: unknown[]; steps: unknown[] },
): CaseSource => source("edits")(name, { keys: {}, states: [], ...input });

const file = (providers: unknown[], version: unknown = 1): string => JSON.stringify({ version, providers });

const typed = (value: string, over: object = {}) => ({ label: " Mine ", value, key: "", checking: false, ...over });

const editUrl = (id: string, url: string) => ({ kind: "editUrl", id, url });

const editKey = (id: string, key: string) => ({ kind: "editKey", id, key });

const add = (fields: object) => ({ kind: "add", fields: { label: "", ...fields } });

const addRouter = add({ kind: "openrouter", secret: "fake-new" });

const during = (at: "check" | "key", event: object) => ({ at, event });

////////////////////////////////
//  Cases

export const providerSettingsCases: CaseSource[] = [
	row("a-key-kind-in-every-state", {
		lines: LINES,
		views: STATES.map((status) => ({ ...ROUTER, status, balance: true })),
	}),
	row("a-url-kind-in-every-state", {
		lines: LINES,
		views: STATES.map((status) => ({ ...HOST, status })),
	}),
	row("facts-and-extra-usage", {
		lines: LINES,
		views: [
			{ ...GO, status: OK, facts: "$1 left", balance: true, extraUsage: false },
			{ ...GO, status: { kind: "none" }, balance: true, extraUsage: true },
			{ ...OLLAMA, status: OK, facts: "3 models" },
		],
	}),
	row("a-plan-or-a-kind-with-no-line", {
		lines: [GO_LINE],
		views: [
			{ ...PAYG, status: OK },
			{ ...ROUTER, status: UNREACHABLE },
		],
	}),
	source("addState")("every-state", { states: [null, ...STATES] }),
	source("addDraft")("every-form", {
		rows: [
			{ line: ROUTER_LINE, typed: typed(" fake-one ") },
			{ line: ROUTER_LINE, typed: typed("  ") },
			{ line: ROUTER_LINE, typed: typed("fake-one", { checking: true }) },
			{ line: GO_LINE, typed: typed("fake-one", { label: "", key: "fake-two" }) },
			{ line: OLLAMA_LINE, typed: typed("") },
			{ line: OLLAMA_LINE, typed: typed("http://desk:11434", { key: "fake-two" }) },
			{ line: COMPATIBLE_LINE, typed: typed(" ", { key: "fake-two" }) },
			{ line: COMPATIBLE_LINE, typed: typed("https://lab.example/v1") },
			{ line: COMPATIBLE_LINE, typed: typed(" https://lab.example/v1 ", { key: " fake-two " }) },
		],
	}),

	source("change")("one-change-each", {
		stored: [ROUTER, GO, HOST],
		changes: [
			{ kind: "add", entry: OLLAMA },
			{ kind: "add", entry: { ...OLLAMA, id: "or1" } },
			{ kind: "add", entry: { ...OLLAMA, label: " " } },
			{ kind: "edit", id: "host1", patch: { url: "https://new.example/v1/" } },
			{ kind: "edit", id: "or1", patch: { label: "Second" } },
			{ kind: "edit", id: "host1", patch: { url: "https://new.example/v1?x=1" } },
			{ kind: "edit", id: "host1", patch: { kind: "ollama", url: "http://desk" } },
			{ kind: "edit", id: "go1", patch: { plan: "payg" } },
			{ kind: "edit", id: "gone", patch: { label: "Second" } },
			{ kind: "extraUsage", id: "go1", on: true },
			{ kind: "extraUsage", id: "or1", on: true },
			{ kind: "extraUsage", id: "gone", on: true },
			{ kind: "remove", id: "go1" },
			{ kind: "remove", id: "gone" },
		],
	}),
	source("change")("reorder", {
		stored: [ROUTER, GO, HOST, OLLAMA],
		changes: [["box1", "go1", "or1", "host1"], ["host1", "gone", "or1"], ["go1", "or1", "go1"], []].map((ids) => ({
			kind: "reorder",
			ids,
		})),
	}),

	source("exportFile")("entries-in-order", {
		entries: [HOST, { ...GO, extraUsage: true }, PAYG, ROUTER, OLLAMA],
	}),
	source("exportFile")("an-address-that-holds-a-credential", {
		entries: [
			{ ...HOST, url: "https://me:fake-pass@lab.example/v1?key=fake-one#part" },
			{ ...OLLAMA, url: "http://me@desk:11434" },
			{ ...OPEN, url: "not a url" },
		],
	}),
	source("importFile")("what-is-listed-is-skipped", {
		stored: [ROUTER, HOST],
		files: [
			file([GO, { ...ROUTER, id: "or2" }, { ...HOST, id: "host2" }, { ...HOST, url: "https://lab.example/v2" }]),
			file([
				{ ...GO, id: "or1", extraUsage: true },
				{ ...PAYG, id: "new-1" },
				{ ...OLLAMA, id: "or1" },
			]),
			file([GO, { ...GO, id: "go2", label: "Second" }]),
			file([]),
		],
	}),
	source("importFile")("only-known-fields-are-read", {
		stored: [],
		files: [file([{ ...HOST, secret: "fake-one", key: "fake-two", extraUsage: true }])],
	}),
	source("importFile")("a-file-refused-whole", {
		stored: [ROUTER],
		files: [
			"",
			"[]",
			"null",
			file([GO], 2),
			file([GO], "1"),
			JSON.stringify({ providers: [GO] }),
			JSON.stringify({ version: 1 }),
			file([GO, { ...HOST, url: "https://me:fake-pass@lab.example/v1" }]),
			file([GO, { ...HOST, id: "a b" }]),
		],
	}),

	edits("adds", {
		entries: [],
		states: [OK, REJECTED, { kind: "none" }, UNREACHABLE, OK, OK, OK, OK],
		steps: [
			add({ kind: "openrouter", label: "  ", secret: " fake-one " }),
			addRouter,
			addRouter,
			addRouter,
			add({ kind: "openrouter", secret: " " }),
			add({ kind: "opencode", secret: "fake-two" }),
			add({ kind: "opencode", plan: "go", secret: "fake-two" }),
			add({ kind: "ollama", secret: "fake-three" }),
			add({ kind: "compatible", secret: "fake-three" }),
			add({ kind: "compatible", url: "http://open.example/v1", secret: "fake-three" }),
			add({ kind: "compatible", label: "Lab", url: "https://lab.example/v1", secret: "fake-three" }),
			add({ kind: "compatible", url: "http://open.example/v1" }),
		].map((edit) => ({ edit })),
	}),
	edits("a-url-edit-sends-the-key-only-to-its-address", {
		entries: [HOST, OPEN],
		keys: { host1: "fake-one", open1: "fake-two" },
		states: [OK, REJECTED, OK, OK],
		steps: [
			editUrl("host1", " https://lab.example/v2 "),
			editUrl("host1", "https://new.example/v1"),
			editKey("host1", " fake-three "),
			editUrl("host1", "https://new.example/v2"),
			editUrl("open1", "http://open.example/v2"),
		].map((edit) => ({ edit })),
	}),
	edits("refused-edits", {
		entries: [HOST, OPEN, ROUTER, OLLAMA],
		keys: { host1: "fake-one" },
		states: [UNREACHABLE, REJECTED, UNREACHABLE],
		steps: [
			editUrl("host1", "https://lab.example/v2"),
			editUrl("host1", " "),
			editUrl("host1", "https://lab.example/v2?x=1"),
			editUrl("or1", "https://lab.example/v2"),
			editUrl("gone", "https://lab.example/v2"),
			editKey("host1", "fake-two"),
			editKey("host1", "fake-two"),
			editKey("host1", " "),
			editKey("open1", "fake-two"),
			editKey("box1", "fake-two"),
			editKey("gone", "fake-two"),
			{ kind: "extraUsage", id: "gone", on: true },
		].map((edit) => ({ edit })),
	}),
	edits("list-edits", {
		entries: [ROUTER, GO, HOST],
		keys: { or1: "fake-one", go1: "fake-two" },
		steps: [
			{ kind: "extraUsage", id: "go1", on: true },
			{ kind: "extraUsage", id: "go1", on: true },
			{ kind: "reorder", ids: ["host1", "or1"] },
			{ kind: "remove", id: "or1" },
			{ kind: "remove", id: "or1" },
		].map((edit) => ({ edit })),
	}),
	edits("two-edits-at-once", {
		entries: [ROUTER, GO, HOST],
		keys: { or1: "fake-one", host1: "fake-two" },
		states: [OK, OK, OK],
		steps: [
			{
				edit: editUrl("host1", "https://lab.example/v2"),
				during: during("check", { kind: "edit", edit: { kind: "extraUsage", id: "go1", on: true } }),
			},
			{
				edit: editKey("host1", "fake-three"),
				during: during("check", { kind: "edit", edit: editUrl("host1", "https://lab.example/v3") }),
			},
		],
	}),
	edits("an-edit-waits-for-the-one-that-stores", {
		entries: [ROUTER],
		keys: { or1: "fake-one" },
		states: [OK],
		steps: [{ edit: addRouter, during: during("key", { kind: "edit", edit: { kind: "remove", id: "or1" } }) }],
	}),
	edits("a-list-changed-between-check-and-write", {
		entries: [HOST, ROUTER],
		keys: { host1: "fake-one", or1: "fake-two" },
		states: [OK, OK, OK, OK],
		steps: [
			{
				edit: editUrl("host1", "https://lab.example/v2"),
				during: during("check", { kind: "list", entries: [GO, { ...HOST, label: "Renamed" }, ROUTER] }),
			},
			{
				edit: editKey("host1", "fake-three"),
				during: during("check", {
					kind: "list",
					entries: [{ ...HOST, url: "https://new.example/v1" }, ROUTER],
				}),
			},
			{
				edit: editKey("or1", "fake-three"),
				during: during("check", { kind: "list", entries: [HOST] }),
			},
			{
				edit: editUrl("host1", "https://lab.example/v2"),
				during: during("check", { kind: "list", entries: [{ ...OLLAMA, id: "host1" }] }),
			},
		],
	}),
	edits("a-list-changed-while-the-key-is-stored", {
		entries: [HOST, ROUTER],
		keys: { host1: "fake-one", or1: "fake-two" },
		states: [OK, OK, OK],
		steps: [
			{
				edit: addRouter,
				during: during("key", { kind: "list", entries: [GO, HOST, ROUTER] }),
			},
			{
				edit: editKey("host1", "fake-three"),
				during: during("key", {
					kind: "list",
					entries: [{ ...HOST, url: "https://new.example/v1" }, ROUTER],
				}),
			},
			{
				edit: editKey("or1", "fake-three"),
				during: during("key", { kind: "list", entries: [HOST] }),
			},
		],
	}),
	edits("a-cancel-counts-until-the-key-store", {
		entries: [HOST],
		keys: { host1: "fake-one" },
		states: [OK, OK, OK, OK, OK],
		steps: [
			{ edit: addRouter, during: during("check", { kind: "cancel" }) },
			{ edit: editUrl("host1", "https://lab.example/v2"), during: during("check", { kind: "cancel" }) },
			{ edit: editKey("host1", "fake-two"), during: during("check", { kind: "cancel" }) },
			{ edit: editKey("host1", "fake-three"), during: during("key", { kind: "cancel" }) },
			{ edit: addRouter, during: during("key", { kind: "cancel" }) },
		],
	}),
	edits("a-failed-write-may-have-landed", {
		entries: [ROUTER, GO],
		keys: { or1: "fake-one", go1: "fake-two" },
		states: [OK, OK],
		steps: [
			{ edit: addRouter, fails: "unwritten" },
			{ edit: addRouter, fails: "written" },
			{ edit: { kind: "remove", id: "or1" }, fails: "unwritten" },
			{ edit: { kind: "remove", id: "go1" }, fails: "written" },
			{ edit: { kind: "remove", id: "or1" } },
		],
	}),

	source("addLine")("each-refusal-then-an-entry", {
		states: [REJECTED, UNREACHABLE, OK, OK],
		adds: [
			{ fields: { kind: "openrouter", label: "", secret: "fake-one" } },
			{ fields: { kind: "openrouter", label: "", secret: "fake-one" } },
			{ fields: { kind: "compatible", label: "", url: "no url" } },
			{ fields: { kind: "compatible", label: "", url: "http://open.example/v1", secret: "fake-one" } },
			{ fields: { kind: "openrouter", label: "", secret: "fake-one" }, fails: "unwritten" },
			{ fields: { kind: "openrouter", label: "", secret: "fake-one" } },
		],
	}),
	source("addLine")("an-add-while-one-is-checking", {
		states: [OK],
		adds: [{ fields: { kind: "openrouter", label: "First", secret: "fake-one" }, during: "add" }],
	}),
	source("addLine")("a-closed-page", {
		states: [OK],
		adds: [{ fields: { kind: "openrouter", label: "First", secret: "fake-one" }, during: "dispose" }],
	}),
];
