// Cases of a session's load. Every session, model and count is made up.

import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Functions & Helpers

const lines = (...items: (object | string)[]): string[] =>
	items.map((item) => (typeof item === "string" ? item : JSON.stringify(item)));

const store = (name: string, cli: string, input: object): CaseSource => ({
	kind: "sessions.storeLoad",
	name,
	input: { cli, ...input },
});

const loadOf = (name: string, held: object, windows: object[] = []): CaseSource => ({
	kind: "sessions.loadOf",
	name,
	input: { held, windows },
});

const said = (model: string, usage: object, more: object = {}) => ({
	type: "assistant",
	message: { role: "assistant", model, usage },
	...more,
});

const asked = { type: "user", message: { role: "user", content: "Go on." } };

const boundary = (metadata: object | undefined) => ({
	type: "system",
	subtype: "compact_boundary",
	...(metadata === undefined ? {} : { compactMetadata: metadata }),
});

const used = (usage: object) => ({ type: "session.usage_record", data: { usage } });

const reply = (model: object | undefined, tokens: object) => ({ type: "assistant", model, tokens });

const exported = (...messages: object[]): string => JSON.stringify({ info: { id: "ses_1" }, messages });

const asks = (id: string, text: string) => ({ id, type: "user", text, time: { created: 1 } });

const answer = (id: string, text: string) => ({
	id,
	type: "assistant",
	model: { id: "up-1", providerID: "made" },
	content: [{ type: "text", text }],
});

/** Three turns, with a session's own fields beside its id. */
const TURNS = JSON.stringify({
	info: { id: "ses_1", title: "Made", tokens: { input: 9 } },
	messages: [
		asks("m1", "One."),
		answer("m2", "Ok."),
		{ type: "idle", outcome: "succeeded" },
		asks("m3", "Two."),
		answer("m4", "Ok."),
		asks("m5", "Three."),
		answer("m6", "Ok."),
	],
});

const compact = (name: string, text: string, keepBytes: number): CaseSource => ({
	kind: "sessions.openCodeCompact",
	name,
	input: { text, keepBytes, summary: "They said One." },
});

const MODELS = JSON.stringify([
	{ providerID: "other", id: "up-1", limit: { context: 5, output: 1 } },
	{ providerID: "made", id: "up-1", limit: { context: 1000, output: 50 } },
	{ providerID: "made", id: "up-2", limit: { context: 1050, input: 922, output: 128 } },
	{ providerID: "made", id: "up-3" },
]);

////////////////////////////////
//  Cases

export const loadCases: CaseSource[] = [
	store("claude-last-request", "claude", {
		lines: lines(
			asked,
			said("claude-made-1", { input_tokens: 2, cache_creation_input_tokens: 100, cache_read_input_tokens: 0 }),
			asked,
			said("claude-made-2", { input_tokens: 3, cache_creation_input_tokens: 7, cache_read_input_tokens: 90 }),
			said("claude-made-3", { input_tokens: 900 }, { isSidechain: true }),
			said("<synthetic>", { input_tokens: 0, output_tokens: 0 }),
			{ type: "assistant", message: { role: "assistant" } },
			{ type: "assistant" },
		),
	}),
	store("claude-after-a-compaction", "claude", {
		lines: lines(
			asked,
			said("claude-made-1", { input_tokens: 150000 }),
			boundary({ trigger: "auto", preTokens: 150000, postTokens: 4000 }),
			{ type: "user", isCompactSummary: true, message: { role: "user", content: "What came before." } },
		),
	}),
	store("claude-a-request-after-a-compaction", "claude", {
		lines: lines(
			said("claude-made-1", { input_tokens: 150000 }),
			boundary({ postTokens: 4000 }),
			asked,
			said("claude-made-1", { input_tokens: 5, cache_read_input_tokens: 4100 }),
		),
	}),
	store("claude-a-compaction-left-no-count", "claude", {
		lines: lines(said("claude-made-1", { input_tokens: 150000 }), boundary(undefined), asked),
	}),
	store("claude-counts-that-are-not-counts", "claude", {
		lines: lines(
			said("claude-made-1", { input_tokens: 1.5, cache_creation_input_tokens: -4, cache_read_input_tokens: "9" }),
			said("claude-made-2", { input_tokens: 1e300, cache_read_input_tokens: null }),
			boundary({ postTokens: "many" }),
			said("claude-made-3", { input_tokens: 5, cache_creation_input_tokens: 2.5, cache_read_input_tokens: [] }),
			"{",
			"",
			"[1]",
			'"text"',
		),
	}),
	store("claude-no-request", "claude", { lines: lines(asked, "caf\u{e9} \u{1F600}") }),
	store("claude-no-rows", "claude", { lines: [] }),
	store("copilot-last-record", "copilot", {
		lines: lines(
			{ type: "session.start", data: { selectedModel: "made-1" } },
			used({
				model: "made-1",
				inputTokens: 100,
				cacheReadTokens: 0,
				cacheWriteTokens: 97,
				maxPromptTokens: 272000,
			}),
			{ type: "assistant.message", data: { model: "made-1" } },
			used({ model: "made-2", inputTokens: 150, cacheReadTokens: 100, cacheWriteTokens: 47 }),
			used({ model: "made-3", inputTokens: 0, maxPromptTokens: 9 }),
			{ type: "session.usage_record" },
			{ type: "session.usage_checkpoint", data: { usage: { inputTokens: 999 } } },
		),
	}),
	store("copilot-its-window", "copilot", {
		lines: lines(
			used({ inputTokens: 100, maxPromptTokens: 1000 }),
			used({ model: "made-1", inputTokens: 120, maxPromptTokens: 272000 }),
			used({ inputTokens: 130, maxPromptTokens: 0 }),
		),
	}),
	store("copilot-no-record", "copilot", { lines: lines({ type: "user.message", data: { content: "Go on." } }) }),
	store("opencode-last-reply", "opencode", {
		text: exported(
			{ type: "user" },
			reply({ id: "up-2", providerID: "made" }, { input: 9, output: 1, cache: { read: 5, write: 1 } }),
			{ type: "idle", outcome: "succeeded" },
			{ type: "user" },
			reply(
				{ id: "up-1", providerID: "made" },
				{ input: 20, output: 3, reasoning: 2, cache: { read: 300, write: 40 } },
			),
			reply({ id: "up-2", providerID: "made" }, { input: 0, output: 0 }),
			{ type: "idle", outcome: "succeeded" },
		),
		models: MODELS,
	}),
	store("opencode-an-input-limit", "opencode", {
		text: exported(reply({ id: "up-2", providerID: "made" }, { input: 7 })),
		models: MODELS,
	}),
	store("opencode-a-model-with-no-limit", "opencode", {
		text: exported(reply({ id: "up-3", providerID: "made" }, { input: 7, cache: { read: "many" } })),
		models: MODELS,
	}),
	store("opencode-a-model-not-listed", "opencode", {
		text: exported(reply({ id: "up-9", providerID: "made" }, { input: 7, cache: 4 })),
		models: MODELS,
	}),
	store("opencode-no-model-list", "opencode", {
		text: exported(reply({ id: "up-1", providerID: "made" }, { input: 7 })),
	}),
	store("opencode-a-reply-names-no-provider", "opencode", {
		text: exported(reply({ id: "up-1" }, { input: 7 }), reply(undefined, { input: 8 })),
		models: MODELS,
	}),
	store("opencode-no-reply", "opencode", { text: exported({ type: "user" }), models: MODELS }),
	store("opencode-a-compaction-not-yet-answered", "opencode", {
		text: exported(
			{ id: "m1", type: "user", text: "One." },
			reply({ id: "up-1", providerID: "made" }, { input: 900 }),
			{ id: "m3", type: "user", text: "Two." },
			reply({ id: "up-1", providerID: "made" }, { input: 950 }),
			{ type: "compaction", status: "completed", metadata: { keepID: "m3" }, summary: "caf\u{e9}" },
			{ type: "idle", outcome: "succeeded" },
		),
		models: MODELS,
	}),
	store("opencode-a-reply-after-a-compaction", "opencode", {
		text: exported(
			reply({ id: "up-1", providerID: "made" }, { input: 900 }),
			{ type: "compaction", status: "completed", summary: "Short." },
			{ type: "user", text: "Go on." },
			reply({ id: "up-2", providerID: "made" }, { input: 40, cache: { read: 2 } }),
		),
		models: MODELS,
	}),
	store("opencode-a-compaction-that-kept-nothing-it-names", "opencode", {
		text: exported(reply({ id: "up-1", providerID: "made" }, { input: 900 }), {
			type: "compaction",
			status: "completed",
			metadata: { keepID: "gone" },
			summary: "Short.",
		}),
		models: MODELS,
	}),
	store("opencode-a-compaction-still-running", "opencode", {
		text: exported(reply({ id: "up-1", providerID: "made" }, { input: 900 }), {
			type: "compaction",
			status: "running",
		}),
		models: MODELS,
	}),
	store("opencode-not-an-export", "opencode", { text: "caf\u{e9}", models: MODELS }),
	loadOf("its-cli-counted-and-gave-the-window", { tokens: 150, model: "made-1", window: 1000, bytes: 4000 }),
	loadOf("the-host-window-comes-first", { tokens: 150, model: "made-1", window: 1000, bytes: 4000 }, [
		{ model: "made-2", window: 5 },
		{ model: "made-1", window: 500 },
		{ model: "made-1", window: 700 },
	]),
	loadOf("the-table-by-prefix", { tokens: 150, model: "claude-made-1", bytes: 0 }),
	loadOf("the-host-over-the-table", { tokens: 150, model: "claude-made-1", bytes: 0 }, [
		{ model: "claude-made-1", window: 1000000 },
	]),
	loadOf("the-default", { tokens: 150, model: "made/up-1", bytes: 0 }),
	loadOf("an-estimate-rounds-half-up", { bytes: 10 }),
	loadOf("an-estimate-of-nothing", { bytes: 0 }, [{ model: "made-1", window: 5 }]),
	loadOf("over-its-window", { tokens: 900, model: "made-1", window: 100, bytes: 1 }),
	{
		kind: "sessions.load",
		name: "claude",
		input: {
			tree: [
				{
					path: ".claude/projects/-work/ld.jsonl",
					text: `${lines(
						{ type: "user", cwd: "/work", message: { role: "user", content: "Go on." } },
						said("claude-made-1", { input_tokens: 2, cache_read_input_tokens: 4000 }),
					).join("\n")}\n`,
				},
			],
			cli: "claude",
			id: "ld",
			windows: [],
		},
	},
	{
		kind: "sessions.load",
		name: "copilot",
		input: {
			tree: [
				{ path: ".copilot/session-state/ld/workspace.yaml", text: "id: ld\ncwd: /work\n" },
				{
					path: ".copilot/session-state/ld/events.jsonl",
					text: `${lines(
						{ type: "session.start", data: { context: { cwd: "/work" } } },
						used({ model: "made-1", inputTokens: 120, maxPromptTokens: 272000 }),
					).join("\n")}\n`,
				},
			],
			cli: "copilot",
			id: "ld",
			windows: [{ model: "made-1", window: 150 }],
		},
	},
	compact("keeps-the-turns-that-fit", TURNS, 400),
	compact("keeps-the-last-turn-when-none-fits", TURNS, 0),
	compact("everything-fits-so-nothing-is-cut", TURNS, 100_000),
	compact("one-turn-has-nothing-above-it", exported(asks("m1", "One."), answer("m2", "Ok.")), 0),
	compact("a-message-of-the-person-with-no-id", exported(answer("m1", "Hi."), { type: "user", text: "One." }), 0),
	compact(
		"a-revert-is-pending",
		JSON.stringify({ info: { id: "ses_1", revert: { messageID: "m3" } }, messages: JSON.parse(TURNS).messages }),
		0,
	),
	compact(
		"carries-the-summary-and-the-messages-an-earlier-compaction-kept",
		exported(
			asks("m1", "One."),
			answer("m2", "Ok."),
			asks("m3", "Two."),
			answer("m4", "Ok."),
			{ id: "m5", type: "compaction", status: "completed", metadata: { keepID: "m3" }, summary: "caf\u{e9}" },
			asks("m6", "Three."),
			answer("m7", "Ok."),
			asks("m8", "Four."),
			answer("m9", "Ok."),
		),
		0,
	),
	compact(
		"nothing-new-since-a-compaction",
		exported(
			asks("m1", "One."),
			answer("m2", "Ok."),
			{ id: "m3", type: "compaction", status: "completed", summary: "Short." },
			asks("m4", "Two."),
			answer("m5", "Ok."),
		),
		0,
	),
	compact("not-an-export", "caf\u{e9}", 0),
	{ kind: "sessions.load", name: "claude-not-found", input: { tree: [], cli: "claude", id: "nope", windows: [] } },
	{ kind: "sessions.load", name: "copilot-not-found", input: { tree: [], cli: "copilot", id: "nope", windows: [] } },
];
