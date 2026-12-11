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

const IDLE = { type: "idle", outcome: "succeeded" };

const compaction = (status: string, summary?: string) => ({
	id: "c1",
	type: "compaction",
	status,
	...(summary === undefined ? {} : { summary }),
});

const summaryOf = (name: string, standing: number, ...messages: object[]): CaseSource => ({
	kind: "sessions.openCodeSummary",
	name,
	input: { text: exported(...messages), standing },
});

type CopilotEvent = [type: string, data?: object] | string;

/** Copilot events, each after the one before it. A string is a line as it stands. */
const events = (...held: CopilotEvent[]): string[] =>
	held.map((event, at) => {
		if (typeof event === "string") return event;
		const [type, data = {}] = event;
		const parentId = at === 0 ? null : `e${at - 1}`;
		return JSON.stringify({ type, data, id: `e${at}`, timestamp: "2026-11-13T00:00:00.000Z", parentId });
	});

const TOLD: CopilotEvent = ["user.message", { content: "One." }];
const TOLD_AGAIN: CopilotEvent = ["user.message", { content: "Two." }];
const REPLIED: CopilotEvent = ["assistant.message", { content: "Ok." }];
const COUNTED: CopilotEvent = ["session.usage_record", { usage: { inputTokens: 9 } }];
const SHUT: CopilotEvent = ["session.shutdown"];
const RESUMED: CopilotEvent = ["session.resume"];

const copilot = (name: string, keepBytes: number, ...held: CopilotEvent[]): CaseSource => ({
	kind: "sessions.copilotCompact",
	name,
	input: { lines: events(...held), keepBytes, summary: "They said One." },
});

const share = (name: string, tokens: number, window: number): CaseSource => ({
	kind: "sessions.compactShare",
	name,
	input: { tokens, window },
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
	summaryOf("completed", 2, asks("m1", "One."), answer("m2", "Ok."), compaction("completed", "They said One."), IDLE),
	summaryOf("still-running", 2, asks("m1", "One."), answer("m2", "Ok.")),
	summaryOf("started-and-not-ended", 2, asks("m1", "One."), answer("m2", "Ok."), compaction("running")),
	summaryOf("ended-another-way", 2, asks("m1", "One."), answer("m2", "Ok."), compaction("failed"), IDLE),
	summaryOf("completed-with-no-summary", 2, asks("m1", "One."), answer("m2", "Ok."), compaction("completed", "")),
	summaryOf("one-it-began-with-does-not-count", 3, asks("m1", "One."), compaction("completed", "Old."), IDLE),
	summaryOf(
		"the-first-one-since",
		1,
		asks("m1", "One."),
		compaction("completed", "New."),
		compaction("completed", "Later."),
	),
	{ kind: "sessions.openCodeSummary", name: "not-an-export", input: { text: "[", standing: 0 } },
	share("under", 79_999, 100_000),
	share("at-four-fifths", 80_000, 100_000),
	share("a-window-of-none", 0, 0),
	share("an-odd-window", 12, 19),
	copilot(
		"keeps-the-last-turn-and-what-led-to-it",
		0,
		["session.start"],
		TOLD,
		["assistant.turn_start"],
		COUNTED,
		REPLIED,
		SHUT,
		RESUMED,
		TOLD_AGAIN,
		["assistant.turn_start"],
		COUNTED,
		REPLIED,
		SHUT,
	),
	copilot("everything-fits", 100_000, ["session.start"], TOLD, REPLIED, SHUT, RESUMED, TOLD_AGAIN, REPLIED),
	copilot("one-turn", 0, ["session.start"], TOLD, REPLIED, SHUT),
	copilot("turns-of-one-sitting", 0, TOLD, REPLIED, TOLD_AGAIN, COUNTED, COUNTED, REPLIED),
	copilot(
		"keeps-the-turns-that-fit",
		500,
		["session.start"],
		TOLD,
		REPLIED,
		TOLD_AGAIN,
		REPLIED,
		["user.message", { content: "Three." }],
		REPLIED,
	),
	copilot(
		"after-its-own-compaction",
		0,
		TOLD,
		REPLIED,
		["session.compaction_complete", { summaryContent: "Sealed." }],
		TOLD,
		REPLIED,
		TOLD_AGAIN,
		REPLIED,
	),
	copilot("after-it-cleared", 0, TOLD, REPLIED, ["session.context_cleared"], TOLD_AGAIN, REPLIED),
	copilot("a-summary-with-no-answer-below-it", 0, ["session.start"], TOLD, SHUT, RESUMED, TOLD_AGAIN, REPLIED),
	copilot("the-first-kept-line-does-not-read", 0, TOLD, REPLIED, SHUT, "{", TOLD_AGAIN, REPLIED),
	copilot("a-kept-line-that-does-not-read", 0, TOLD, REPLIED, TOLD_AGAIN, "{", COUNTED, REPLIED),
	copilot("no-message-of-the-person", 0, ["session.start"], REPLIED),
	{ kind: "sessions.copilotCompact", name: "not-events", input: { lines: ["caf\u{e9}"], keepBytes: 0, summary: "" } },
	{
		kind: "sessions.rpcRead",
		name: "each-kind-of-line",
		input: {
			chunks: [
				'{"id":1,"result":{"b":1,"a":[2]}}\n{"id":2,"error":{"code":-32600,"message":"Bad."}}\n',
				'{"method":"thread/started","params":{"id":"t1"}}\n{"id":"q1","method":"approve","params":[1]}\n',
				'{"id":7,"method":"approve"}\n{"id":3}\n{"id":4,"error":{}}\n{"method":"idle"}\n',
			],
		},
	},
	{
		kind: "sessions.rpcRead",
		name: "lines-that-are-nothing",
		input: { chunks: ['{"id":"1","result":1}\n[1]\nnot json\n\n{"result":1}\n{"id":1.5,"result":null}\n'] },
	},
	{
		kind: "sessions.rpcRead",
		name: "a-line-across-chunks-and-an-unfinished-one",
		input: { chunks: ['{"id":1,"res', 'ult":"caf\u{e9}"}', '\n{"id":2,"result"'] },
	},
	{ kind: "sessions.rpcRead", name: "no-chunks", input: { chunks: [] } },
	{
		kind: "sessions.rpcWrite",
		name: "a-request-a-notice-and-a-refusal",
		input: { id: 3, peer: "q1", method: "thread/read", params: '{"threadId":"t1","b":[1,null]}' },
	},
	{
		kind: "sessions.rpcPeer",
		name: "answers-a-refusal-and-notices-in-any-order",
		input: {
			script: [
				"read a",
				`printf '%s\\n' '{"method":"late","params":{"n":1}}' '{"id":1,"result":{"b":1,"a":2}}'`,
				"read b",
				`printf '%s\\n' '{"id":2,"error":{"code":-32000,"message":"No."}}'`,
				"read c",
				`printf '%s\\n' '{"method":"soon","params":[2]}'`,
				"read d",
			].join("; "),
			steps: [
				{ do: "call", method: "one" },
				{ do: "call", method: "two" },
				{ do: "notify", method: "three" },
				{ do: "notice", method: "soon" },
				{ do: "notice", method: "late" },
			],
		},
	},
	{
		kind: "sessions.rpcPeer",
		name: "a-request-of-the-peers-is-refused",
		input: {
			script: [
				"read a",
				`printf '%s\\n' '{"id":"q1","method":"approve","params":{}}'`,
				"read refusal",
				`printf '%s\\n' "{\\"id\\":1,\\"result\\":$refusal}"`,
				"read b",
			].join("; "),
			steps: [{ do: "call", method: "one" }],
		},
	},
	{
		kind: "sessions.rpcPeer",
		name: "no-answer-in-time-then-the-peer-exits",
		input: {
			script: "read a; read b; exit 0",
			steps: [
				{ do: "call", method: "one", timeoutMs: 200 },
				{ do: "notice", method: "never", timeoutMs: 200 },
				{ do: "notify", method: "two" },
				{ do: "call", method: "three" },
				{ do: "call", method: "four" },
			],
		},
	},
	{
		kind: "sessions.rpcPeer",
		name: "a-peer-that-never-starts",
		input: { script: "exit 3", steps: [{ do: "call", method: "one" }] },
	},
	{
		kind: "sessions.rpcWrite",
		name: "a-numbered-peer-and-no-params",
		input: { id: 1, peer: 7, method: "initialized", params: "null" },
	},
	{ kind: "sessions.load", name: "claude-not-found", input: { tree: [], cli: "claude", id: "nope", windows: [] } },
	{ kind: "sessions.load", name: "copilot-not-found", input: { tree: [], cli: "copilot", id: "nope", windows: [] } },
];
