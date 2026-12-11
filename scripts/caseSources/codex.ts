// Cases of Codex threads. Every thread, turn and count is made up.

import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Interfaces & Types

interface Step {
	method: string;
	result?: unknown;
	refused?: string;
}

interface Scripted {
	answers?: Step[];
	notices?: { method: string; params: unknown }[];
	rollouts?: { file: string; lines: (object | string)[] }[];
}

////////////////////////////////
//  Constants

const ROLLOUT = "/codex/sessions/rollout-t1.jsonl";

////////////////////////////////
//  Functions & Helpers

const text = (value: object | string): string => (typeof value === "string" ? value : JSON.stringify(value));

const thread = (more: object = {}) => ({
	id: "t1",
	cwd: "/work",
	cliVersion: "0.164.0",
	name: null,
	preview: "Write the printer.\nThen the tests.",
	updatedAt: 1_794_535_200,
	path: ROLLOUT,
	...more,
});

const turn = (id: string, items: (object | string)[], more: object = {}) => ({
	id,
	items,
	status: "completed",
	startedAt: 1_794_535_201,
	...more,
});

const asks = (words: string) => ({ type: "userMessage", id: "u", content: [{ type: "text", text: words }] });

const says = (words: string, phase = "final_answer") => ({ type: "agentMessage", id: "a", text: words, phase });

const compaction = { type: "contextCompaction", id: "c" };

/** A message row of a rollout. `of` is the turn it names. */
const held = (role: string, words: string, of = "auto-compact-0") => ({
	type: "response_item",
	metadata: { retained_source: { id: { message_id: "m", turn_id: of, role } } },
	payload: {
		type: "message",
		role,
		content: [{ type: role === "assistant" ? "output_text" : "input_text", text: words }],
	},
});

const begins = (id: string) => ({ type: "event_msg", payload: { type: "task_started", turn_id: id } });

/** Codex's own context, which names no source. */
const context = {
	type: "response_item",
	metadata: null,
	payload: { type: "message", role: "user", content: [{ type: "input_text", text: "The folder is /work." }] },
};

const ofCodex = (name: string, turns: unknown[], rollout: (object | string)[] = [], more: object = {}): CaseSource => ({
	kind: "handoff.ofCodex",
	name,
	input: { thread: text(thread()), turns: text(turns), rollout: rollout.map(text), ...more },
});

const store = (name: string, call: object, { answers = [], notices = [], rollouts = [] }: Scripted): CaseSource => ({
	kind: "sessions.codexStore",
	name,
	input: {
		call,
		answers: answers.map(({ method, result, refused }) => ({
			method,
			...(refused === undefined ? { result: JSON.stringify(result ?? null) } : { refused }),
		})),
		notices: notices.map(({ method, params }) => ({ method, params: JSON.stringify(params) })),
		rollouts: rollouts.map(({ file, lines }) => ({ file, lines: lines.map(text) })),
	},
});

const read = (found: object | undefined): Step =>
	found === undefined
		? { method: "thread/read", refused: "thread not loaded: t9" }
		: { method: "thread/read", result: { thread: found } };

const page = (method: string, data: unknown, nextCursor: string | null = null): Step => ({
	method,
	result: { data, nextCursor },
});

const usage = (threadId: string, inputTokens: unknown, modelContextWindow: unknown = 258_400) => ({
	method: "thread/tokenUsage/updated",
	params: { threadId, turnId: "u2", tokenUsage: { last: { inputTokens, outputTokens: 70 }, modelContextWindow } },
});

const TWO_TURNS = [
	turn("u1", [asks("Write the printer."), says("It is written.")]),
	turn("u2", [asks("Go on."), says("Done.")]),
];

/** A turn's end, as the app server tells it. */
const ended = (id: string, items: object[], status = "completed") => ({
	method: "turn/completed",
	params: { threadId: "f1", turn: { id, items, status } },
});

/** A fork, and the turn that asks it for its summary. */
const SUMMARIZED: Step[] = [
	{ method: "thread/fork", result: { thread: thread({ id: "f1", path: null, ephemeral: true }), model: "model-a" } },
	{ method: "turn/start", result: { turn: { id: "s1", items: [], status: "inProgress" } } },
];

/** The thread a compaction makes. */
const REMADE: Step[] = [
	{ method: "thread/start", result: { thread: thread({ id: "t7" }) } },
	{ method: "thread/inject_items", result: {} },
	{ method: "thread/name/set", result: {} },
];

const HANDOFF = {
	from: { cli: "Claude Code", sessionId: "s1", version: "2.1.323", path: "/sessions/old.jsonl" },
	summary: "The parser is done.",
	entries: [
		{ kind: "message", text: "Write the printer." },
		{ kind: "call", name: "Read", input: '{"file_path":"/work/a.ts"}', result: "parse" },
		{ kind: "answer", text: "The printer is written." },
	],
	files: ["/work/printer.ts"],
	left: 0,
	unfinished: false,
};

////////////////////////////////
//  Cases

export const codexHandoffCases: CaseSource[] = [
	ofCodex("each-kind-of-item", [
		turn("u1", [
			asks("Write the printer."),
			{ type: "reasoning", id: "r", summary: ["Thinking."], content: [] },
			says("I will read the parser first.", "commentary"),
			{
				type: "commandExecution",
				id: "x1",
				command: "cat a.ts",
				cwd: "/work",
				aggregatedOutput: "parse\n",
				exitCode: 0,
				status: "completed",
			},
			{
				type: "commandExecution",
				id: "x2",
				command: "false",
				aggregatedOutput: "",
				exitCode: 1,
				status: "failed",
			},
			{ type: "commandExecution", id: "x3", command: "rm a.ts", cwd: "/work", status: "declined" },
			{
				type: "fileChange",
				id: "f1",
				status: "completed",
				changes: [
					{ path: "/work/printer.ts", kind: { type: "add" }, diff: "+print" },
					{ path: "/work/index.ts", kind: { type: "update", move_path: null }, diff: "+export" },
				],
			},
			{
				type: "fileChange",
				id: "f2",
				status: "failed",
				changes: [{ path: "/work/other.ts", kind: { type: "delete" }, diff: "" }],
			},
			{
				type: "mcpToolCall",
				id: "m1",
				server: "notes",
				tool: "find",
				arguments: { query: "printer" },
				status: "completed",
				result: {
					content: [{ type: "text", text: "One note." }, { type: "image" }, { type: "text", text: "Two." }],
				},
				error: null,
			},
			{
				type: "mcpToolCall",
				id: "m2",
				server: "notes",
				tool: "save",
				arguments: {},
				status: "failed",
				result: null,
				error: { message: "No such note." },
			},
			{
				type: "dynamicToolCall",
				id: "d1",
				tool: "lookup",
				arguments: "plain",
				status: "completed",
				success: true,
				contentItems: [
					{ type: "inputText", text: "Found." },
					{ type: "inputImage", imageUrl: "x" },
				],
			},
			{ type: "webSearch", id: "w1", query: "printers" },
			{ type: "plan", id: "p1", text: "1. Print." },
			says("The printer is written."),
		]),
	]),
	ofCodex("a-turn-still-running", [
		turn("u1", [asks("Hello"), says("Hello.")]),
		turn(
			"u2",
			[asks("Run the tests."), { type: "commandExecution", id: "x1", command: "test", status: "inProgress" }],
			{ status: "inProgress", startedAt: null },
		),
	]),
	ofCodex("a-turn-that-was-stopped", [turn("u1", [asks("Hello"), says("Hello.")], { status: "interrupted" })]),
	ofCodex("its-own-compaction-keeps-the-turns-before", [
		turn("u1", [asks("Hello"), says("Hello.")]),
		turn("u2", [compaction]),
		turn("u3", [asks("Go on."), says("Done.")]),
	]),
	ofCodex("empty-texts-and-odd-parts", [
		turn("u1", [
			{
				type: "userMessage",
				id: "u",
				content: [
					{ type: "text", text: "  " },
					{ type: "image", url: "x" },
				],
			},
			{
				type: "userMessage",
				id: "u",
				content: [
					{ type: "text", text: "First." },
					{ type: "localImage", path: "a.png" },
					{ type: "text", text: "Second." },
				],
			},
			says(" \n"),
			says("Read."),
			"no row",
			{ id: "no type" },
		]),
	]),
	ofCodex(
		"injected-before-between-and-after-its-turns",
		[turn("u1", [asks("Go on."), says("Going.")]), turn("u2", [asks("And now?"), says("Done.")])],
		[
			{ type: "session_meta", payload: { id: "t1" } },
			context,
			held("user", "Seeded question."),
			held("assistant", "Seeded answer."),
			begins("u1"),
			held("user", "Go on.", "u1"),
			held("assistant", "Going.", "u1"),
			held("developer", "Not a turn of talk."),
			'{"type":"response_item","metadata":{"retained_source"',
			held("user", "Between the turns."),
			begins("u2"),
			begins("u2"),
			held("assistant", "After the last turn."),
			held("assistant", " "),
		],
	),
	ofCodex(
		"a-turn-the-rollout-does-not-place",
		[turn("u1", [asks("Go on."), says("Going.")]), turn("u2", [asks("And now?"), says("Done.")])],
		[held("user", "Seeded question."), begins("u2"), held("assistant", "Seeded late.")],
	),
	ofCodex("a-seed-and-no-turn", [], [held("user", "Seeded question."), held("assistant", "Seeded answer.")]),
	ofCodex("no-conversation", [], [context, begins("u1")]),
	ofCodex("a-turn-without-items", [turn("u1", [asks("Hello")]), { id: "u2", status: "completed" }]),
	ofCodex("a-turn-that-is-no-row", [turn("u1", [asks("Hello")]), "u2"]),
	ofCodex(
		"cut-to-size",
		[turn("u1", [asks("a".repeat(300)), says("b".repeat(300))]), turn("u2", [asks("Short."), says("Shorter.")])],
		[],
		{ maxBytes: 100 },
	),
];

export const codexStoreCases: CaseSource[] = [
	store(
		"list-in-pages-with-each-title",
		{ do: "list" },
		{
			answers: [
				page(
					"thread/list",
					[
						thread({ name: " The printer " }),
						thread({ id: "t2", cwd: null, updatedAt: 1_794_535_200.9 }),
						thread({ id: "t3", preview: " \n", path: null }),
					],
					"next",
				),
				page("thread/list", [
					thread({ id: null }),
					thread({ id: "t5", updatedAt: "now" }),
					"no row",
					thread({ id: "t6", preview: "\n Second line first" }),
				]),
			],
		},
	),
	store("list-below-a-folder", { do: "list", folder: "/work/app" }, { answers: [page("thread/list", [])] }),
	store("list-that-does-not-read", { do: "list" }, { answers: [{ method: "thread/list", result: { threads: [] } }] }),
	store("list-refused", { do: "list" }, { answers: [{ method: "thread/list", refused: "No." }] }),
	store("find", { do: "find", id: "t1" }, { answers: [read(thread())] }),
	store("find-none", { do: "find", id: "t9" }, { answers: [read(undefined)] }),
	store(
		"read-turns-in-pages-with-a-seed",
		{ do: "read", id: "t1" },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", [TWO_TURNS[0]], "more"),
				page("thread/turns/list", [TWO_TURNS[1]]),
			],
			rollouts: [
				{
					file: ROLLOUT,
					lines: [held("user", "Seeded question."), held("assistant", "Seeded answer."), begins("u1")],
				},
			],
		},
	),
	store(
		"read-with-no-rollout-file",
		{ do: "read", id: "t1" },
		{ answers: [read(thread({ path: null })), page("thread/turns/list", TWO_TURNS)] },
	),
	store(
		"read-with-a-rollout-that-is-gone",
		{ do: "read", id: "t1" },
		{ answers: [read(thread()), page("thread/turns/list", TWO_TURNS)] },
	),
	store("read-unknown", { do: "read", id: "t9" }, { answers: [read(undefined)] }),
	store(
		"read-no-conversation",
		{ do: "read", id: "t1" },
		{ answers: [read(thread()), page("thread/turns/list", [])], rollouts: [{ file: ROLLOUT, lines: [] }] },
	),
	store(
		"write-a-seed-with-a-model",
		{ do: "write", handoff: HANDOFF, folder: "/work/app", model: "model-a" },
		{
			answers: [
				{ method: "thread/start", result: { thread: thread({ id: "t7" }), model: "model-a" } },
				{ method: "thread/inject_items", result: {} },
				{ method: "thread/name/set", result: {} },
			],
		},
	),
	store(
		"write-that-starts-no-thread",
		{ do: "write", handoff: HANDOFF, folder: "/work/app" },
		{ answers: [{ method: "thread/start", result: { thread: {} } }] },
	),
	store(
		"write-whose-seed-is-refused",
		{ do: "write", handoff: HANDOFF, folder: "/work/app" },
		{
			answers: [
				{ method: "thread/start", result: { thread: thread({ id: "t7" }) } },
				{ method: "thread/inject_items", refused: "Too large." },
				{ method: "thread/delete", refused: "No." },
			],
		},
	),
	store(
		"write-whose-name-is-refused",
		{ do: "write", handoff: HANDOFF, folder: "/work/app" },
		{
			answers: [
				{ method: "thread/start", result: { thread: thread({ id: "t7" }) } },
				{ method: "thread/inject_items", result: {} },
				{ method: "thread/name/set", refused: "Too long." },
				{ method: "thread/delete", result: {} },
			],
		},
	),
	store(
		"move",
		{ do: "move", id: "t1", folder: "/work/app" },
		{
			answers: [
				read(thread()),
				{ method: "thread/resume", result: { thread: thread({ cwd: "/work/app" }), cwd: "/work/app" } },
			],
		},
	),
	store("move-to-where-it-is", { do: "move", id: "t1", folder: "/work" }, { answers: [read(thread())] }),
	store(
		"move-that-stays",
		{ do: "move", id: "t1", folder: "/work/app" },
		{ answers: [read(thread()), { method: "thread/resume", result: { thread: thread() } }] },
	),
	store(
		"move-refused",
		{ do: "move", id: "t1", folder: "/work/app" },
		{ answers: [read(thread()), { method: "thread/resume", refused: "The thread is archived." }] },
	),
	store("move-unknown", { do: "move", id: "t9", folder: "/work/app" }, { answers: [read(undefined)] }),
	store(
		"load-counted",
		{ do: "load", id: "t1" },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", TWO_TURNS),
				{ method: "thread/resume", result: { thread: thread(), model: "model-a" } },
			],
			notices: [usage("t0", 9), usage("t1", 17_148)],
			rollouts: [{ file: ROLLOUT, lines: [held("user", "Seeded caf\u{e9}."), begins("u1"), begins("u2")] }],
		},
	),
	store(
		"load-after-its-compaction",
		{ do: "load", id: "t1" },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", [
					TWO_TURNS[0],
					turn("u2", [compaction]),
					turn("u3", [asks("Go on."), says("Done.")]),
				]),
				{ method: "thread/resume", result: { thread: thread() } },
			],
			notices: [usage("t1", 0, 0)],
			rollouts: [
				{
					file: ROLLOUT,
					lines: [
						held("user", "Before it."),
						begins("u1"),
						begins("u2"),
						held("user", "Since it."),
						begins("u3"),
					],
				},
			],
		},
	),
	store(
		"load-with-no-turn-since-its-compaction",
		{ do: "load", id: "t1" },
		{
			answers: [read(thread()), page("thread/turns/list", [TWO_TURNS[0], turn("u2", [compaction])])],
			rollouts: [{ file: ROLLOUT, lines: [begins("u1"), begins("u2"), held("user", "Since it.")] }],
		},
	),
	store(
		"load-a-seed-and-no-turn",
		{ do: "load", id: "t1" },
		{
			answers: [read(thread()), page("thread/turns/list", [])],
			rollouts: [
				{ file: ROLLOUT, lines: [held("user", "Seeded question."), held("assistant", "Seeded answer.")] },
			],
		},
	),
	store(
		"load-with-no-count",
		{ do: "load", id: "t1" },
		{
			answers: [
				read(thread({ path: null })),
				page("thread/turns/list", TWO_TURNS),
				{ method: "thread/resume", result: {} },
			],
		},
	),
	store(
		"load-with-a-count-that-is-none",
		{ do: "load", id: "t1" },
		{
			answers: [
				read(thread({ path: null })),
				page("thread/turns/list", TWO_TURNS),
				{ method: "thread/resume", result: { model: "model-a" } },
			],
			notices: [usage("t1", -1, 1.5)],
		},
	),
	store("load-unknown", { do: "load", id: "t9" }, { answers: [read(undefined)] }),
	store(
		"compact-above-the-last-turn",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{
			answers: [
				read(thread({ name: "The printer" })),
				page("thread/turns/list", TWO_TURNS),
				...SUMMARIZED,
				...REMADE,
			],
			notices: [ended("other", [says("Not this one.")]), ended("s1", [says("They wrote"), says("the printer.")])],
			rollouts: [{ file: ROLLOUT, lines: [held("user", "Seeded question."), begins("u1"), begins("u2")] }],
		},
	),
	store(
		"compact-keeps-the-turns-that-fit",
		{ do: "compact", id: "t1", keepBytes: 450 },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", [
					TWO_TURNS[0],
					turn("u2", [
						asks("List it."),
						{ type: "commandExecution", id: "x", command: "ls", aggregatedOutput: "a.ts" },
					]),
					turn("u3", [asks("Go on."), says("Done.")]),
				]),
				...SUMMARIZED,
				...REMADE,
			],
			notices: [ended("s1", [says("They wrote the printer.")])],
			rollouts: [
				{ file: ROLLOUT, lines: [begins("u1"), begins("u2"), begins("u3"), held("user", "Told since.")] },
			],
		},
	),
	store(
		"compact-a-seed-above-the-first-turn",
		{ do: "compact", id: "t1", keepBytes: 100_000 },
		{
			answers: [read(thread()), page("thread/turns/list", TWO_TURNS), ...SUMMARIZED, ...REMADE],
			notices: [ended("s1", [says("A seed.")])],
			rollouts: [{ file: ROLLOUT, lines: [held("user", "Seeded question."), begins("u1"), begins("u2")] }],
		},
	),
	store(
		"compact-after-its-own-compaction",
		{ do: "compact", id: "t1", keepBytes: 100_000 },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", [
					TWO_TURNS[0],
					turn("u2", [compaction]),
					turn("u3", [asks("Go on."), says("Done.")]),
				]),
				...SUMMARIZED,
				...REMADE,
			],
			notices: [ended("s1", [says("Sealed, then more.")])],
		},
	),
	store(
		"compact-with-nothing-above-the-first-turn",
		{ do: "compact", id: "t1", keepBytes: 100_000 },
		{ answers: [read(thread({ path: null })), page("thread/turns/list", TWO_TURNS)] },
	),
	store(
		"compact-with-no-turn-since-its-compaction",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{ answers: [read(thread()), page("thread/turns/list", [TWO_TURNS[0], turn("u2", [compaction])])] },
	),
	store(
		"compact-whose-summary-does-not-come",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{ answers: [read(thread()), page("thread/turns/list", TWO_TURNS), ...SUMMARIZED] },
	),
	store(
		"compact-whose-summary-turn-fails",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{
			answers: [read(thread()), page("thread/turns/list", TWO_TURNS), ...SUMMARIZED],
			notices: [ended("s1", [says("Half a summary.")], "failed")],
		},
	),
	store(
		"compact-whose-fork-is-refused",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", TWO_TURNS),
				{ method: "thread/fork", refused: "The thread is archived." },
			],
		},
	),
	store(
		"compact-whose-new-thread-takes-no-items",
		{ do: "compact", id: "t1", keepBytes: 0 },
		{
			answers: [
				read(thread()),
				page("thread/turns/list", TWO_TURNS),
				...SUMMARIZED,
				{ method: "thread/start", result: { thread: thread({ id: "t7" }) } },
				{ method: "thread/inject_items", refused: "Too large." },
				{ method: "thread/delete", result: {} },
			],
			notices: [ended("s1", [says("They wrote the printer.")])],
		},
	),
	store("compact-unknown", { do: "compact", id: "t9", keepBytes: 0 }, { answers: [read(undefined)] }),
	store("a-call-past-its-script", { do: "read", id: "t1" }, { answers: [read(thread())] }),
];
