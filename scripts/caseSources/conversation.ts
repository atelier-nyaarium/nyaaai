// Conversation run cases. Every value is made up.

import type { CaseSource } from "../caseAdapter";
import { caseOf } from "./catalogKit";
import { call, finish, type Json, text } from "./codecFixtures";
import { A, KEY, LUNA, START, sse, USAGE } from "./lifecycleKit";
import { ran } from "./threadKit";
import { DONE_TEXT, frame } from "./transportKit";

////////////////////////////////
//  Constants

const READ = {
	name: "read",
	description: "Reads a file.",
	inputSchema: {
		type: "object",
		properties: { path: { type: "string" } },
		required: ["path"],
		additionalProperties: false,
	},
	concurrent: true,
};

const WRITE = {
	name: "write",
	description: "Writes a file.",
	inputSchema: {
		type: "object",
		properties: { path: { type: "string" }, text: { type: "string" } },
		required: ["path", "text"],
		additionalProperties: false,
	},
};

const OPTIONS = {
	use: { name: "chat", requires: [], hides: true },
	tag: { feature: "chat" },
	rules: [],
	tools: [READ, WRITE],
};

const PATH_A = '{"path":"a"}';

////////////////////////////////
//  Functions & Helpers

const says = (content: string): Json => sse([frame(text(content)), frame(finish("stop", USAGE)), DONE_TEXT]);

/** One step asking for these calls, by tool and arguments. */
const calls = (...each: Array<[string, string]>): Json =>
	sse([
		...each.map(([name, args], index) => frame(call(index, { id: `call_${index}`, name, args }))),
		frame(finish("tool_calls", USAGE)),
		DONE_TEXT,
	]);

const ends = (reason: string): Json => sse([frame(text("Part of")), frame(finish(reason, USAGE)), DONE_TEXT]);

const ok = (result: string): Json => ({ status: "ok", result: { text: result, isError: false } });

const send = (message: string, deadlineMs?: number): Json => ({
	kind: "send",
	message: { text: message },
	...(deadlineMs === undefined ? {} : { deadlineMs }),
});

const onStore = (event: string, nth = 1) => ({ kind: "store", event, nth });
const onTool = (tool: string, nth = 1) => ({ kind: "tool", tool, nth });
const onState = (nth = 1) => ({ kind: "state", nth });
const onSeen = (nth = 1) => ({ kind: "seen", nth });
const onLive = (frameKind: string, nth = 1) => ({ kind: "live", frame: frameKind, nth });

const hook = (when: Json, does: Json): Json => ({ when, do: does });
const fault = (when: Json, does: "throw" | "reject" | "hang"): Json => ({ when, fault: does });
const interrupt = { kind: "interrupt", reason: "person" };
const steer = (message: string): Json => ({ kind: "steer", message: { text: message } });
const withdraw = { kind: "withdraw" };
const advance = (ms: number): Json => ({ kind: "advance", ms });
const sendFrom = (message: string): Json => ({ kind: "send", message: { text: message } });
const rewind = (message: string): Json => ({ kind: "rewind", message });
const redo = { kind: "redo" };
const clearAbove = (row: string): Json => ({ kind: "clearAbove", row });
const uncut = { kind: "uncut" };
const branch = (through: string): Json => ({ kind: "branch", through });

/** Two reads asked as one group. */
const TWO_READS = calls(["read", PATH_A], ["read", '{"path":"b"}']);

const run = (name: string, held: Json): CaseSource =>
	caseOf("conversation.run")(name, {
		startMs: START,
		entries: [A],
		keys: { a: KEY },
		rows: [LUNA],
		exchanges: [],
		thread: { id: "t1", model: LUNA, events: [] },
		options: OPTIONS,
		idPrefix: "x",
		host: { answers: {}, states: [] },
		steps: [send("Hello.")],
		hooks: [],
		...held,
	});

////////////////////////////////
//  Cases

export const conversationCases: CaseSource[] = [
	run("run-a-plain-answer-is-done-in-one-step", { exchanges: [says("Hi there.")] }),
	run("run-a-tool-round-carries-the-call-and-its-result", {
		exchanges: [calls(["read", PATH_A]), says("The file says one.")],
		host: { answers: { read: [ok("one")] }, states: [] },
	}),
	run("run-concurrent-neighbours-go-together-and-the-rest-alone", {
		exchanges: [
			calls(["read", PATH_A], ["read", '{"path":"b"}'], ["write", '{"path":"c","text":"t"}']),
			says("Done."),
		],
		host: { answers: { read: [ok("one"), ok("two")], write: [ok("written")] }, states: [] },
	}),
	run("run-the-engine-refuses-bad-calls-and-tells-the-model", {
		exchanges: [calls(["nope", "{}"], ["read", "{"], ["read", '{"path":3}']), says("Sorry.")],
	}),

	run("run-a-steer-during-a-call-is-taken-after-that-step", {
		exchanges: [calls(["read", PATH_A]), says("Also noted.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		hooks: [hook(onTool("read"), steer("And b too."))],
	}),
	run("run-a-withdrawn-steer-is-never-taken", {
		exchanges: [calls(["read", PATH_A]), says("Read it.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		hooks: [hook(onLive("stepSnapshot"), steer("Never mind.")), hook(onTool("read"), withdraw)],
	}),
	run("run-a-steer-while-the-last-step-streams-adds-a-step", {
		exchanges: [says("First."), says("Second.")],
		hooks: [hook(onLive("stepSnapshot"), steer("One more thing."))],
	}),
	run("run-a-withdraw-right-after-a-steer-during-a-call", {
		exchanges: [calls(["read", PATH_A]), says("Read it.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		hooks: [hook(onTool("read"), steer("And b too.")), hook(onStore("message", 2), withdraw)],
	}),

	run("run-an-interrupt-during-a-call-leaves-it-unsettled", {
		exchanges: [calls(["read", PATH_A])],
		host: { answers: { read: [ok("one")] }, states: [] },
		hooks: [hook(onTool("read"), interrupt)],
	}),
	run("run-a-steer-left-waiting-by-an-interrupt-trails-into-the-next-run", {
		exchanges: [calls(["read", PATH_A]), says("Both noted.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		steps: [send("Hello."), send("Go on.")],
		hooks: [hook(onLive("stepSnapshot"), steer("Waits.")), hook(onTool("read"), interrupt)],
	}),
	run("run-an-interrupt-while-a-step-streams", {
		exchanges: [says("Never seen.")],
		hooks: [hook(onLive("stepSnapshot"), interrupt)],
	}),
	run("run-a-deadline-passes-during-a-call", {
		exchanges: [calls(["read", PATH_A])],
		host: { answers: { read: [ok("one")] }, states: [] },
		steps: [send("Hello.", 1000)],
		hooks: [hook(onTool("read"), advance(2000))],
	}),
	run("run-a-step-cap-stops-a-model-that-keeps-calling", {
		exchanges: [calls(["read", PATH_A]), calls(["read", PATH_A])],
		host: { answers: { read: [ok("one"), ok("one")] }, states: [] },
		options: { ...OPTIONS, stepCap: 2 },
	}),
	run("run-a-steer-during-the-capped-steps-call-is-never-taken", {
		exchanges: [calls(["read", PATH_A]), calls(["read", PATH_A])],
		host: { answers: { read: [ok("one"), ok("one")] }, states: [] },
		options: { ...OPTIONS, stepCap: 2 },
		hooks: [hook(onTool("read", 2), steer("Late."))],
	}),

	run("run-no-model-fails-with-its-notice", { thread: { id: "t1", events: [] } }),
	run("run-a-cut-output-and-a-filtered-one-fail", {
		exchanges: [ends("length"), ends("content_filter")],
		steps: [send("Write a lot."), send("Write it again.")],
	}),
	run("run-a-second-send-while-one-works-is-busy", {
		exchanges: [says("Hi there.")],
		hooks: [hook(onState(), sendFrom("Hello again."))],
	}),
	run("run-the-state-note-and-the-system-prompt", {
		exchanges: [calls(["read", PATH_A]), says("Done.")],
		host: { answers: { read: [ok("one")] }, states: ["The cursor is on line 3.", null] },
		options: {
			...OPTIONS,
			sections: [{ title: "Role", body: "You edit files." }],
			rules: [{ title: "House rules", body: "Answer briefly." }],
		},
	}),
	run("run-a-new-run-carries-the-finished-runs-turns", {
		exchanges: [says("Again.")],
		thread: { id: "t1", model: LUNA, events: ran(1, START - 1000) },
	}),

	run("run-a-failed-store-breaks-the-conversation", {
		exchanges: [calls(["read", PATH_A])],
		host: { answers: { read: [ok("one")] }, states: [] },
		steps: [send("Hello."), send("Go on.")],
		hooks: [hook(onStore("stepEnded"), steer("Too late."))],
		faults: [fault(onStore("stepEnded"), "reject")],
	}),
	run("run-a-call-that-rejects-without-a-stop-fails-the-run", {
		exchanges: [calls(["read", PATH_A]), says("Back again.")],
		steps: [send("Hello."), send("Go on.")],
		faults: [fault(onTool("read"), "reject")],
	}),
	run("run-a-member-that-throws-at-once-lets-the-other-land-first", {
		exchanges: [TWO_READS],
		host: { answers: { read: [ok("two")] }, states: [] },
		faults: [fault(onTool("read"), "throw")],
	}),
	run("run-a-refused-member-between-two-answered-lands-in-index-order", {
		exchanges: [calls(["read", PATH_A], ["read", "{"], ["read", '{"path":"b"}']), says("Done.")],
		host: { answers: { read: [ok("one"), ok("two")] }, states: [] },
	}),
	run("run-a-stop-while-a-group-waits-keeps-the-answer-that-came", {
		exchanges: [TWO_READS],
		host: { answers: { read: [ok("one"), ok("two")] }, states: [] },
		hooks: [hook(onTool("read", 2), interrupt)],
	}),

	run("run-a-state-that-never-answers-ends-at-an-interrupt", {
		hooks: [hook(onState(), interrupt)],
		faults: [fault(onState(), "hang")],
	}),
	run("run-a-seen-that-never-answers-ends-at-the-deadline", {
		steps: [send("Hello.", 1000)],
		hooks: [hook(onSeen(), advance(2000))],
		faults: [fault(onSeen(), "hang")],
	}),
	run("run-a-steer-and-an-interrupt-from-the-first-messages-store", {
		hooks: [hook(onStore("message"), steer("Early.")), hook(onStore("message"), interrupt)],
	}),
	run("run-an-interrupt-from-the-turn-ends-store-does-nothing", {
		exchanges: [says("Hi there.")],
		hooks: [hook(onStore("turnEnd"), interrupt)],
	}),

	run("run-a-rewind-then-a-send-leaves-the-rewound-run-out", {
		exchanges: [says("One."), says("Two."), says("Three.")],
		steps: [send("First."), send("Second."), rewind("x5"), send("Third.")],
	}),
	run("run-a-rewind-then-redo-brings-the-run-back", {
		exchanges: [says("One."), says("Two.")],
		steps: [send("First."), send("Second."), rewind("x5"), redo],
	}),
	run("run-clear-above-then-a-send-leaves-the-cleared-run-out", {
		exchanges: [says("One."), says("Two."), says("Three.")],
		steps: [send("First."), send("Second."), clearAbove("x3"), send("Third.")],
	}),
	run("run-clear-above-then-uncut-brings-the-run-back", {
		exchanges: [says("One."), says("Two.")],
		steps: [send("First."), send("Second."), clearAbove("x3"), uncut],
	}),
	run("run-a-branch-after-two-runs-holds-the-rows-above", {
		exchanges: [says("One."), says("Two.")],
		steps: [send("First."), send("Second."), branch("x3")],
	}),
	run("run-commands-between-runs-are-busy-while-a-run-works", {
		exchanges: [says("Hi there.")],
		hooks: [
			hook(onState(), rewind("x2")),
			hook(onState(), redo),
			hook(onState(), clearAbove("x2")),
			hook(onState(), uncut),
			hook(onState(), branch("x2")),
		],
	}),
];
