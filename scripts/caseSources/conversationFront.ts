// Conversation front cases: what a cold point takes, and what waits for one. Run with bun scripts/cases.ts.

import type { CaseSource } from "../caseAdapter";
import type { Json } from "./codecFixtures";
import {
	advance,
	calls,
	hook,
	interrupt,
	OPTIONS,
	ok,
	onLive,
	onTool,
	PATH_A,
	READ,
	run,
	says,
	send,
} from "./conversation";

////////////////////////////////
//  Constants

/** Past the longest cache lifetime. */
const LAPSED = 3_600_001;

const CHANGED = {
	...OPTIONS,
	rules: [{ title: "Style", body: "Be brief." }],
	pinned: [{ key: "workspace", lines: ["Folder: /home/a"] }],
	reminders: true,
	tools: [READ],
};

const VERDICT = {
	name: "verdict",
	schema: {
		type: "object",
		properties: { good: { type: "boolean" } },
		required: ["good"],
		additionalProperties: false,
	},
};

const WRITE_C = '{"path":"c","text":"t"}';

////////////////////////////////
//  Functions & Helpers

const use = (options: Json): Json => ({ kind: "use", options });
const reopen = (options: Json): Json => ({ kind: "reopen", options });
const reload: Json = { kind: "reload" };
const rewind = (message: string): Json => ({ kind: "rewind", message });

const reminded = (key: string, line: string, lifetime: "passing" | "lasting"): Json => ({
	key,
	lines: [line],
	lifetime,
});

const sendWith = (text: string, reminders: Json[]): Json => ({ kind: "send", message: { text, reminders } });
const steerWith = (text: string, reminders: Json[]): Json => ({ kind: "steer", message: { text, reminders } });

////////////////////////////////
//  Cases

export const frontCases: CaseSource[] = [
	run("front-a-hot-conversation-keeps-its-front-and-its-tools", {
		exchanges: [says("Hi."), calls(["write", WRITE_C]), says("Written.")],
		host: { answers: { write: [ok("written")] }, states: [] },
		steps: [send("Hello."), use(CHANGED), send("Write c.")],
	}),
	run("front-a-lapsed-lifetime-takes-the-new-front", {
		exchanges: [says("Hi."), says("Brief.")],
		steps: [send("Hello."), use(CHANGED), advance(LAPSED), send("Again.")],
	}),
	run("front-a-reload-takes-the-new-front", {
		exchanges: [says("Hi."), says("Brief.")],
		steps: [send("Hello."), use(CHANGED), reload, send("Again.")],
	}),
	run("front-a-rewind-past-a-cold-point-sends-the-front-the-record-names", {
		exchanges: [says("Hi."), says("Brief."), says("Hi again.")],
		steps: [send("Hello."), use(CHANGED), reload, send("Again."), use(OPTIONS), rewind("x6"), send("Once more.")],
	}),
	run("front-a-rewind-past-a-cold-point-with-a-new-front-is-cold", {
		exchanges: [says("Hi."), says("Brief."), says("Brief again.")],
		steps: [send("Hello."), use(CHANGED), reload, send("Again."), rewind("x6"), send("Once more.")],
	}),
	run("front-a-new-answer-schema-is-a-cold-point", {
		exchanges: [says("Hi."), says('{"good":true}')],
		steps: [send("Hello."), { kind: "send", message: { text: "Judge it." }, answer: VERDICT }],
	}),
	run("front-a-reopened-conversation-with-the-same-front-stays-hot", {
		exchanges: [says("Hi."), says("Hi again.")],
		steps: [send("Hello."), reopen(OPTIONS), send("Again.")],
	}),
	run("front-a-reopened-conversation-with-a-new-front-is-cold", {
		exchanges: [says("Hi."), says("Brief.")],
		steps: [send("Hello."), reopen(CHANGED), send("Again.")],
	}),
	run("front-passing-reminders-shed-and-keys-replace-only-at-a-cold-point", {
		exchanges: [says("Hi."), says("Hi again."), says("Still here.")],
		steps: [
			sendWith("Hello.", [
				reminded("clock", "Time: 09:00", "passing"),
				reminded("folder", "Folder: /a", "lasting"),
			]),
			sendWith("Again.", [reminded("folder", "Folder: /b", "lasting")]),
			advance(LAPSED),
			sendWith("Once more.", [reminded("clock", "Time: 10:00", "passing")]),
		],
	}),
	run("front-a-rewound-newest-reminder-replaces-nothing", {
		exchanges: [says("Hi."), says("Hi again."), says("Still here.")],
		steps: [
			sendWith("Hello.", [reminded("folder", "Folder: /a", "lasting")]),
			sendWith("Again.", [reminded("folder", "Folder: /b", "lasting")]),
			rewind("x6"),
			advance(LAPSED),
			send("Once more."),
		],
	}),
	run("front-a-join-left-untaken-sheds-once-a-later-run-answered-it", {
		exchanges: [calls(["read", PATH_A]), says("Both noted."), says("Done.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		steps: [send("Hello."), advance(LAPSED), send("Go on."), advance(LAPSED), send("Again.")],
		hooks: [
			hook(onLive("stepSnapshot"), steerWith("Waits.", [reminded("clock", "Time: 11:00", "passing")])),
			hook(onTool("read"), interrupt),
		],
	}),
	run("front-a-join-the-cold-step-takes-keeps-its-passing-reminder", {
		exchanges: [calls(["read", PATH_A]), says("Both read.")],
		host: { answers: { read: [ok("one")] }, states: [] },
		steps: [send("Read a.")],
		hooks: [
			hook(onTool("read"), steerWith("And b.", [reminded("clock", "Time: 10:00", "passing")])),
			hook(onTool("read"), advance(LAPSED)),
		],
	}),
];
