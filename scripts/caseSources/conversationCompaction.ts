// Conversation compaction cases. Run with bun scripts/cases.ts.

import type { StepPart } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import type { Json } from "./codecFixtures";
import {
	advance,
	CODING,
	clearAbove,
	fault,
	hook,
	interrupt,
	OPTIONS,
	ok,
	onLive,
	onTool,
	READ,
	run,
	says,
	send,
	uncompact,
} from "./conversation";
import { A, GO, KEY, LUNA, OPUS, START } from "./lifecycleKit";
import { bound, opened, result, runs, settled, step, summary } from "./threadKit";

////////////////////////////////
//  Interfaces & Types

type Past = readonly [tool: string, args: string, text: string, effect?: object];

////////////////////////////////
//  Constants

const SMALL = 1000;
/** Holds two pieces of the long turns, and the run's request. */
const PIECES = 5000;
/** Holds a summary request's frame, and turns shorter than its summary. */
const NARROW = 1500;
/** A summary budget of four thousand characters. */
const ROOMY = 20_000;
/** Holds a summary request's frame and a few short turns, but less than half its summary. */
const SHORT = 2000;
/** A pool of two thousand tokens, and pieces of about eight thousand characters. */
const PIECE_ROUTE = 4000;
/** Its fixed reserve outgrows the prompt its first priced tier leaves: no pool, but larger pieces. */
const TIERED = 20_000;
const TIER = 4000;

const THEN = START - 10_000;

const BUSY = {
	status: 429,
	headers: [["content-type", "application/json"]],
	chunks: ['{"error":{"code":429,"message":"The upstream is busy."}}'],
};

const NOTES = {
	name: "notes",
	description: "Reads the notes.",
	inputSchema: { type: "object", properties: {}, additionalProperties: false },
	pinned: true,
};

const RESTORES = { ...OPTIONS, tools: [{ ...READ, restores: true }, NOTES] };

const LONG = "x".repeat(1100);

const path = (file: string): string => JSON.stringify({ path: file });

////////////////////////////////
//  Functions & Helpers

function past(n: number, ...each: Past[]): ThreadEvent[] {
	const at = THEN + n * 100;
	const asked = each.map(([tool, args], index): StepPart => ({ kind: "call", index, tool, arguments: args }));
	return [
		...opened(n, at),
		step(`r${n}`, `s${n}`, at + 1, asked),
		...each.map(([, , text, effect], index) =>
			result(`r${n}`, `s${n}`, index, {
				result: { text, isError: false },
				...(effect === undefined ? {} : { effect: effect as never }),
			}),
		),
		settled(`r${n}`, at + 2),
	];
}

const summedIn = (n: number, held: object): ThreadEvent[] => [
	...opened(n, THEN + n * 100),
	summary("c1", `r${n}`, THEN + n * 100, held),
	step(`r${n}`, `s${n}`, THEN + n * 100 + 1),
	settled(`r${n}`, THEN + n * 100 + 2),
];

const record = (...events: ThreadEvent[][]): Json => ({ id: "t1", model: LUNA, events: events.flat() });

const TWO_LONG = record(past(1, ["read", path("a"), LONG]), past(2, ["read", path("b"), LONG]));

/** Run 1 with a passing and a lasting reminder, and a reminder message after its step. */
const REMINDED = past(1, ["read", path("a"), LONG]).flatMap((event): ThreadEvent[] => {
	if (event.kind === "message")
		return [
			{
				...event,
				reminders: [
					{ lifetime: "lasting", lines: ["cwd: /work"] },
					{ lifetime: "passing", lines: ["board reordered"] },
				],
			},
		];
	if (event.kind !== "runSettled") return [event];
	return [
		{
			kind: "message",
			id: "e1",
			at: event.at,
			engine: true,
			text: "",
			reminders: [{ lifetime: "lasting", act: true, lines: ["agent a finished"] }],
		},
		bound("e1", "r1", false),
		{ kind: "messageTaken", message: "e1", after: "s1" },
		{
			kind: "message",
			id: "e2",
			at: event.at,
			engine: true,
			text: "",
			reminders: [{ lifetime: "passing", lines: ["job 4 ended"] }],
		},
		bound("e2", "r1", false),
		{ kind: "messageTaken", message: "e2", after: "s1" },
		event,
	];
});

const summed = (text: string, ...restore: number[]): Json => says(JSON.stringify({ summary: text, restore }));

const skill = (name: string, body: string): Json => ({ key: `skill:${name}`, lines: [body], skill: name });

/** Three loaded skills, oldest first, below a pinned item no compaction drops. */
const skilled = (lines: number) => ({
	...OPTIONS,
	pinned: [
		{ key: "workspace", lines: ["Folder: /home/a"] },
		skill("debug", `Debug: ${"trace first. ".repeat(lines)}`),
		skill("prose", `Prose: ${"short lines. ".repeat(lines)}`),
		skill("tests", `Tests: ${"by behavior. ".repeat(lines)}`),
	],
});
const SKILLED = skilled(4);

const keeps = (text: string, ...skills: string[]): Json => says(JSON.stringify({ summary: text, skills }));

const host = (answers: Json = {}, over: Json = {}): Json => ({
	answers,
	states: [],
	compactor: { model: OPUS },
	...over,
});

const failed = (text: string): Json => ({ kind: "throw", message: text });

const refuses: Json = {
	status: 400,
	headers: [["content-type", "application/json"]],
	chunks: ['{"error":{"code":400,"message":"Bad request."}}'],
};

const onRequest = (nth = 1) => ({ kind: "request", nth });
const onCompactor = { kind: "compactor", nth: 1 };
const compactAbove = (row: string): Json => ({ kind: "compactAbove", row });
const reload: Json = { kind: "reload" };

const compacts = (name: string, held: Json): CaseSource =>
	run(name, {
		rows: [LUNA, OPUS],
		promptLimits: { [LUNA]: SMALL },
		thread: TWO_LONG,
		options: RESTORES,
		host: host(),
		steps: [send("Go on.")],
		...held,
	});

////////////////////////////////
//  Cases

export const compactionCases: CaseSource[] = [
	compacts("run-a-stale-read-is-elided-without-a-summary", {
		exchanges: [says("Done.")],
		thread: record(
			past(1, ["read", path("a"), LONG + LONG, { kind: "read", file: "a", from: 1, to: 9 }]),
			past(2, ["write", path("a"), "ok", { kind: "written", files: ["a"] }]),
		),
	}),
	compacts("run-a-compaction-restores-pinned-and-picked-reads", {
		exchanges: [summed("## Goal\nShip it.", 2), says("Done.")],
		thread: record(
			past(1, ["notes", "{}", "Use tabs."], ["read", path("a"), LONG]),
			past(2, ["read", path("b"), LONG]),
			[
				...opened(3, THEN + 300),
				step("r3", "s3", THEN + 301, [
					{ kind: "thought", type: "reasoning.text", segments: [{ kind: "content", text: "Hm." }] },
					{ kind: "text", text: "Kept." },
				]),
				settled("r3", THEN + 302),
			],
		),
		host: host({
			notes: [ok("Use spaces.")],
			read: [{ ...ok("two"), effect: { kind: "read", file: "b", from: 1, to: 1, whole: true } }],
		}),
	}),
	compacts("run-a-pinned-read-past-its-share-is-restored-cut-to-it", {
		promptLimits: { [LUNA]: 4 * SMALL },
		exchanges: [summed("Short."), says("Done.")],
		thread: record(
			past(1, ["notes", "{}", "Use tabs."], ["read", path("a"), "x".repeat(6000)]),
			past(2, ["read", path("b"), "y".repeat(6000)]),
		),
		host: host({ notes: [ok("Use spaces. ".repeat(50))] }),
	}),
	compacts("run-the-summarizer-sizes-at-the-rate-the-run-learned", {
		promptLimits: { [LUNA]: SMALL, [OPUS]: 3 * SMALL },
		thread: record(),
		exchanges: [says("Hi."), says('{"summary":"Read a."}'), summed("Read a, then said hi."), says("Done.")],
		steps: [
			send("Hello."),
			{ kind: "apply", events: past(1, ["read", path("a"), "x".repeat(20_000)]) },
			send("Go on."),
		],
	}),
	compacts("run-turns-past-the-summarizers-window-go-in-pieces", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: PIECES },
		exchanges: [says('{"summary":"First."}'), summed("First, then second."), says("Done.")],
		thread: record(past(1, ["read", path("a"), "x".repeat(9000)]), past(2, ["read", path("b"), "y".repeat(9000)])),
	}),
	compacts("run-a-summarizer-route-too-narrow-for-a-summary-sizes-no-piece", {
		entries: [A, GO],
		keys: { a: KEY, go: KEY },
		promptLimits: { [LUNA]: PIECES, [`openrouter ${OPUS}`]: NARROW, [`opencode ${OPUS}`]: PIECES },
		exchanges: [says('{"summary":"First."}'), summed("First, then second."), says("Done.")],
		thread: record(past(1, ["read", path("a"), "x".repeat(9000)]), past(2, ["read", path("b"), "y".repeat(9000)])),
	}),
	compacts("run-the-summarizer-sizes-from-the-smallest-piece-not-the-smallest-pool", {
		entries: [A, GO],
		keys: { a: KEY, go: KEY },
		promptLimits: { [LUNA]: PIECES, [`openrouter ${OPUS}`]: PIECE_ROUTE, [`opencode ${OPUS}`]: TIERED },
		promptTiers: { [`opencode ${OPUS}`]: [0, TIER] },
		exchanges: [
			says('{"summary":"First."}'),
			says('{"summary":"First, then second."}'),
			summed("First, second, then third."),
			says("Done."),
		],
		thread: record(past(1, ["read", path("a"), "x".repeat(9000)]), past(2, ["read", path("b"), "y".repeat(9000)])),
	}),
	compacts("run-no-summarizer-route-wide-enough-for-a-summary-ends-before-a-piece", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: NARROW },
		exchanges: [],
		thread: record(past(1, ["read", path("a"), "x".repeat(9000)]), past(2, ["read", path("b"), "y".repeat(9000)])),
	}),
	compacts("run-a-summary-piece-at-exactly-its-room-is-sent", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: PIECES },
		exchanges: [summed("Read a."), says("Done.")],
		thread: record(past(1, ["read", path("a"), "x".repeat(11_988)])),
	}),
	compacts("run-a-final-summary-piece-that-fits-goes-whole", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: PIECES },
		exchanges: [says('{"summary":"First."}'), summed("First, then second."), says("Done.")],
		thread: record(
			past(1, ["read", path("a"), "x".repeat(9000)]),
			past(2, ["read", path("b"), "y".repeat(11_965)]),
		),
	}),
	compacts("run-turns-that-fit-a-middle-piece-but-not-the-last-close-with-a-piece-of-no-turns", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: PIECES },
		exchanges: [says('{"summary":"Read a."}'), summed("Read a, closed."), says("Done.")],
		thread: record(past(1, ["read", path("a"), "x".repeat(12_100)])),
	}),
	compacts("run-a-tiered-summarizer-route-sizes-pieces-below-its-tier", {
		promptLimits: { [LUNA]: PIECES, [OPUS]: 1_000_000 },
		promptTiers: { [OPUS]: [0, TIER] },
		exchanges: [says('{"summary":"First."}'), summed("First, then second."), says("Done.")],
		thread: record(past(1, ["read", path("a"), "x".repeat(9000)]), past(2, ["read", path("b"), "y".repeat(9000)])),
	}),
	compacts("run-the-summarizer-reads-lasting-reminders-alone", {
		exchanges: [summed("Short."), says("Done.")],
		thread: record(REMINDED, past(2, ["read", path("b"), LONG])),
	}),
	compacts("run-a-pick-over-the-budget-is-named-as-not-restored", {
		exchanges: [summed("Short.", 1, 2), says("Done.")],
		host: host({ read: [ok("z".repeat(300))] }),
	}),
	compacts("run-a-pick-that-fails-is-restored-as-its-error", {
		exchanges: [summed("Short.", 1), says("Done.")],
		host: host({ read: [failed("No such file.")] }),
	}),
	compacts("run-no-compaction-model-drops-history", {
		exchanges: [says("Done.")],
		host: host({}, { compactor: null }),
	}),
	compacts("run-a-summary-never-in-its-schema-stands-as-text", {
		exchanges: [says("Plain."), says("Plain."), says("Plain."), says("Done.")],
	}),
	compacts("run-an-empty-summary-drops-history", { exchanges: [summed(" "), says("Done.")] }),
	compacts("run-a-compaction-keeps-the-skills-its-summary-names", {
		options: SKILLED,
		exchanges: [keeps("## Goal\nShip it.", "tests", "debug"), says("Done."), says("Done again.")],
		steps: [send("Go on."), send("Again.")],
	}),
	compacts("run-a-summary-that-names-every-skill-drops-none", {
		options: SKILLED,
		exchanges: [keeps("## Goal\nShip it.", "debug", "prose", "tests", "other"), says("Done.")],
	}),
	compacts("run-a-summary-that-names-no-skill-drops-them-all", {
		options: SKILLED,
		exchanges: [keeps("## Goal\nShip it."), says("Done.")],
	}),
	compacts("run-a-summary-is-offered-no-skill-the-mode-keeps", {
		options: {
			...OPTIONS,
			mode: { ...CODING, kept: [{ key: "skill:style", lines: ["Style: short lines."] }] },
			pinned: [skill("debug", "Debug: trace first.")],
		},
		exchanges: [keeps("## Goal\nShip it."), says("Done.")],
	}),
	compacts("run-a-mode-keeps-its-skills-first-through-a-compaction", {
		options: {
			...OPTIONS,
			mode: {
				...CODING,
				kept: [
					{ key: "skill:notes", lines: ["Notes: date each one."] },
					{ key: "skill:style", lines: ["Style: short lines."] },
				],
			},
			pinned: [skill("debug", "Debug: trace first."), skill("style", "Style: loaded too.")],
		},
		exchanges: [keeps("## Goal\nShip it."), says("Done."), says("Done again.")],
		steps: [send("Go on."), send("Again.")],
	}),
	compacts("run-a-summary-with-no-skills-list-keeps-the-newest-that-fit", {
		options: skilled(8),
		exchanges: [
			says('{"summary":"Read a."}'),
			says('{"summary":"Read a."}'),
			says('{"summary":"Read a."}'),
			says("Done."),
		],
	}),
	compacts("run-an-empty-summary-drops-history-and-no-skill", {
		options: SKILLED,
		exchanges: [keeps(" ", "debug"), says("Done.")],
	}),
	compacts("run-a-failed-summarizer-ends-the-run-and-drops-nothing", { exchanges: [says("Plain."), refuses] }),
	compacts("run-a-stop-during-the-summarizers-request", {
		exchanges: [summed("Short.")],
		hooks: [hook(onRequest(), interrupt)],
	}),
	compacts("run-a-stop-as-a-held-summary-is-released-sends-nothing", {
		exchanges: [BUSY, summed("Short."), says("Done.")],
		hooks: [
			...["One.", "Two.", "Three."].map((text) => hook(onLive("held"), { kind: "steer", message: { text } })),
			hook(onLive("held"), advance(120_000)),
			hook(onLive("released"), interrupt),
		],
	}),
	compacts("run-reads-after-a-host-failure-during-restore-are-named-as-not-restored", {
		exchanges: [summed("Short.", 1, 2, 3), says("Done.")],
		thread: record(
			past(1, ["read", path("a"), LONG]),
			past(2, ["read", path("b"), LONG]),
			past(3, ["read", path("c"), LONG]),
		),
		host: host({ read: [ok("one")] }),
		faults: [fault(onTool("read", 2), "reject")],
	}),
	compacts("run-a-stop-during-a-restored-read-lands-the-summary", {
		exchanges: [summed("Short.", 1, 2)],
		host: host({ read: [ok("one"), ok("two")] }),
		hooks: [hook(onTool("read", 2), interrupt)],
	}),
	compacts("run-a-second-compaction-carries-the-first", {
		exchanges: [summed("Both.", 1), says("Done.")],
		thread: record(
			past(1, ["read", path("a"), "one"]),
			summedIn(2, {
				text: "First.",
				covers: runs("r1"),
				restored: [
					{ id: "c1/0", callId: "c1/0", tool: "read", arguments: path("a"), text: "one", isError: false },
				],
			}),
			past(3, ["read", path("b"), LONG + LONG]),
		),
		host: host({ read: [ok("one again")] }),
	}),

	compacts("run-compact-above-then-a-send-carries-its-summary", {
		exchanges: [says('{"summary":"Read a."}'), says("Done.")],
		steps: [compactAbove("m2"), send("Go on.")],
	}),
	compacts("front-a-compaction-after-a-sent-front-is-a-cold-point", {
		exchanges: [
			says('{"summary":"Read a."}'),
			says("Done."),
			says('{"summary":"Read a and b."}'),
			says("Done again."),
		],
		steps: [compactAbove("m2"), send("Go on."), compactAbove("x8"), send("Again.")],
	}),
	compacts("front-a-reload-during-a-compaction-waits-for-the-next-request", {
		exchanges: [summed("Short."), says("Done."), says("Done again.")],
		steps: [send("Go on."), send("Again.")],
		hooks: [hook(onCompactor, reload)],
	}),
	compacts("run-compact-above-then-its-undo-brings-the-run-back", {
		exchanges: [says('{"summary":"Read a."}')],
		steps: [compactAbove("m2"), uncompact, uncompact],
	}),
	compacts("run-clear-above-deletes-the-run-and-keeps-the-summary", {
		exchanges: [says('{"summary":"Read a."}'), says("Done.")],
		steps: [compactAbove("m2"), clearAbove, clearAbove, uncompact, send("Go on.")],
	}),
	compacts("run-compact-above-covers-nothing-a-summary-covers", {
		exchanges: [says('{"summary":"Read a."}')],
		thread: record(
			past(1, ["read", path("a"), "one"]),
			past(2, ["read", path("b"), "two"]),
			summedIn(3, { text: "Read a and b.", covers: runs("r1", "r2") }),
		),
		steps: [compactAbove("m2")],
	}),
	compacts("run-compact-above-short-turns-fit-a-summarizer-shorter-than-its-summary", {
		promptLimits: { [LUNA]: ROOMY, [OPUS]: SHORT },
		exchanges: [says('{"summary":"Read a."}')],
		thread: record(past(1, ["read", path("a"), "one"]), past(2, ["read", path("b"), "two"])),
		steps: [compactAbove("m2")],
	}),
	compacts("run-compact-above-without-a-row-or-a-model", {
		host: { answers: {}, states: [] },
		steps: [compactAbove("s9"), compactAbove("m2")],
	}),
	compacts("run-compact-above-fails-with-its-notice", { exchanges: [refuses], steps: [compactAbove("m2")] }),
	compacts("run-compact-above-is-busy-until-an-interrupt-stops-it", {
		exchanges: [says('{"summary":"Read a."}')],
		steps: [compactAbove("m2")],
		hooks: [hook(onCompactor, send("Hello.")), hook(onRequest(), interrupt)],
	}),
];
