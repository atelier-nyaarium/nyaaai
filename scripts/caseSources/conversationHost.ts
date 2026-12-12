// Conversation host cases. Run with bun scripts/cases.ts.

import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import type { Json } from "./codecFixtures";
import {
	calls,
	fault,
	hook,
	interrupt,
	OPTIONS,
	ok,
	onStore,
	onTool,
	PATH_A,
	READ,
	run,
	say,
	says,
	send,
	steer,
} from "./conversation";
import { LUNA, OPUS, START } from "./lifecycleKit";
import { call, compacted, opened, ran, result, settled, step } from "./threadKit";

////////////////////////////////
//  Functions & Helpers

const apply = (...events: ThreadEvent[]): Json => ({ kind: "apply", events });

const titled: ThreadEvent = { kind: "titled", title: "Files", by: "person" };

const REJECTED: Json = {
	status: 400,
	headers: [["content-type", "application/json"]],
	chunks: ['{"error":{"code":400,"message":"Reasoning must go to the provider that created it."}}'],
};

const readsOnce: Json = {
	exchanges: [calls(["read", PATH_A]), says("One."), says("Two.")],
	host: { answers: { read: [ok("one")] }, states: [] },
	steps: [send("Read a."), send("Go on.")],
};

////////////////////////////////
//  Cases

export const hostCases: CaseSource[] = [
	run("run-a-run-worked-elsewhere-is-busy-then-carried", {
		exchanges: [says("Noted.")],
		steps: [
			apply(...opened(1, START)),
			send("Too soon."),
			apply(step("r1", "s1", START, [call(0)]), result("r1", "s1", 0), settled("r1", START)),
			send("Go on."),
		],
	}),
	run("run-a-model-picked-during-a-run-is-the-next-runs", {
		...readsOnce,
		rows: [LUNA, OPUS],
		hooks: [hook(onTool("read"), apply({ kind: "configured", model: OPUS }, titled))],
	}),
	run("run-a-summary-or-a-settle-during-a-run-is-busy", {
		...readsOnce,
		thread: { id: "t1", model: LUNA, events: ran(1, START - 1000) },
		steps: [send("Read a.")],
		exchanges: [calls(["read", PATH_A]), says("One.")],
		hooks: [
			hook(onTool("read"), apply(compacted("c1", START, "r1"))),
			hook(onTool("read"), apply(titled, settled("x1", START))),
		],
	}),
	run("run-thoughts-a-host-refused-stay-out-of-the-run", {
		thread: {
			id: "t1",
			model: LUNA,
			events: [
				...opened(1, START - 1000),
				{
					...step("r1", "s1", START - 999, [
						{ kind: "thought", type: "reasoning.text", segments: [{ kind: "content", text: "Hm." }] },
						{ kind: "text", text: "One." },
					]),
					producer: { entry: "a", label: "A", kind: "openrouter", model: LUNA },
				},
				settled("r1", START - 998),
			],
		},
		exchanges: [REJECTED, calls(["read", PATH_A]), says("Two.")],
		host: { answers: { read: [ok("two")] }, states: [] },
	}),
	run("run-a-batch-with-a-refused-event-lands-nothing", { steps: [apply(titled, settled("r9", START))] }),
	run("run-options-used-during-a-run-are-the-next-runs", {
		...readsOnce,
		hooks: [hook(onTool("read"), { kind: "use", options: { ...OPTIONS, tools: [READ] } })],
	}),
	run("run-a-host-names-the-message-the-run-and-their-slots", {
		exchanges: [says("Hi there.")],
		steps: [
			{
				kind: "send",
				message: { id: "m1", text: "Hello.", slots: { host: { from: "phone" } } },
				runId: "r1",
				slots: { host: { review: 1 } },
			},
			{ kind: "rewind", message: "m1", slots: { host: { receipt: "a" } } },
		],
	}),
	run("run-a-run-elsewhere-goes-on-past-a-busy-send", {
		steps: [apply(titled, ...opened(1, START))],
		hooks: [
			hook(onStore("titled"), send("Hello.")),
			hook(onStore("runStarted"), apply(step("r1", "s1", START), settled("r1", START))),
		],
	}),
	run("run-compact-above-while-a-run-elsewhere-lands-is-busy", {
		thread: { id: "t1", model: LUNA, events: ran(1, START - 1000) },
		host: { answers: {}, states: [], compactor: { model: LUNA } },
		steps: [apply(titled, ...opened(2, START))],
		hooks: [hook(onStore("titled"), { kind: "compactAbove", row: "m2" })],
	}),
	run("run-a-send-under-a-known-run-id-lands-nothing", {
		thread: { id: "t1", model: LUNA, events: ran(1, START - 1000) },
		steps: [{ kind: "send", message: { text: "Hello." }, runId: "r1" }],
	}),
	run("run-a-send-under-a-known-run-id-lets-the-next-send-start", {
		exchanges: [says("Hi again.")],
		thread: { id: "t1", model: LUNA, events: ran(1, START - 1000) },
		steps: [{ kind: "send", message: { text: "Hello." }, runId: "r1" }, send("Go on.")],
	}),
	run("run-a-say-then-a-send-from-a-store-joins-the-sends-run", {
		exchanges: [says("Hi."), says("Also hi.")],
		steps: [apply(titled)],
		hooks: [hook(onStore("titled"), say("Also.")), hook(onStore("titled"), send("Hello."))],
	}),
	run("run-a-lost-run-is-settled-then-a-send-starts", {
		exchanges: [says("Hi again.")],
		thread: {
			id: "t1",
			model: LUNA,
			events: [...opened(1, START - 1000), step("r1", "s1", START - 999, [call(0)])],
		},
		steps: [apply(settled("r1", START, "lost")), send("Go on.")],
	}),
	run("run-a-send-behind-a-runs-settle-starts", {
		exchanges: [says("One."), says("Two.")],
		hooks: [hook(onStore("runSettled"), apply(titled)), hook(onStore("titled"), send("Go on."))],
	}),
	run("run-a-compaction-its-host-throws-in-lets-a-send-start", {
		exchanges: [says("Hi again.")],
		thread: { id: "t1", model: LUNA, events: [...ran(1, START - 1000), ...ran(2, START - 500)] },
		host: { answers: {}, states: [], compactor: { model: LUNA } },
		steps: [{ kind: "compactAbove", row: "m2" }, send("Go on.")],
		faults: [fault({ kind: "compactor", nth: 1 }, "reject")],
	}),
	run("run-a-summary-behind-a-failed-store-throws-it", {
		exchanges: [says("One.")],
		hooks: [hook(onStore("stepEnded"), apply(compacted("c1", START, "r1")))],
		faults: [fault(onStore("stepEnded"), "reject")],
	}),
	run("run-a-refused-send-never-acts-on-the-run-it-was-named-as", {
		steps: [apply(titled, ...opened(1, START))],
		hooks: [
			hook(onStore("titled"), { kind: "send", message: { text: "Hello." }, runId: "r1" }),
			hook(onStore("titled"), steer("Also b.")),
			hook(onStore("titled"), interrupt),
			hook(onStore("runStarted"), apply(step("r1", "s1", START), settled("r1", START))),
		],
	}),
];
