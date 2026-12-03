// Synthetic handoff cases.

import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import { SyntheticSession } from "@nyaaai/testkit/claudeSession";
import type { CaseSource } from "../caseAdapter";
import type { HandoffOfClaudeInput } from "../caseGroups/handoff";

////////////////////////////////
//  Constants

const NOW_MS = 1_794_535_200_000;
/** JSON escapes its quote. */
const SECRET = 'fake-"key"-0123456789';

////////////////////////////////
//  Functions & Helpers

class Session extends SyntheticSession {
	tool(id: string, name: string, input: object, more: object = {}): string {
		return this.chain({
			type: "assistant",
			message: { role: "assistant", content: [{ type: "tool_use", id, name, input }] },
			...more,
		});
	}

	result(id: string, content: unknown, more: object = {}, failed = false): string {
		const part = { type: "tool_result", tool_use_id: id, content, ...(failed ? { is_error: true } : {}) };
		return this.chain({ type: "user", message: { role: "user", content: [part] }, ...more });
	}

	/** A `user` row with more keys. */
	marked(text: string, more: object): string {
		return this.chain({ type: "user", message: { role: "user", content: text }, ...more });
	}

	fails(): string {
		const content = [{ type: "text", text: "Usage limit reached" }];
		return this.chain({
			type: "assistant",
			isApiErrorMessage: true,
			message: { role: "assistant", model: "<synthetic>", content },
		});
	}
}

const ofClaude = (
	name: string,
	build: (session: Session) => void,
	more: Omit<HandoffOfClaudeInput, "lines"> = {},
): CaseSource => {
	const session = new Session();
	build(session);
	return {
		kind: "handoff.ofClaude",
		name,
		input: { lines: session.lines, ...more } satisfies HandoffOfClaudeInput,
	};
};

/** 113 bytes: results 20, then inputs 14, above the last message. */
const sized = (session: Session) => {
	session.user("old ask");
	session.compacts("0123456789", []);
	session.user("first ask.");
	session.tool("t1", "Read", { a: 1 });
	session.result("t1", "result one");
	session.says("answer one");
	session.tool("t2", "Read", { a: 2 });
	session.result("t2", "result two");
	session.user("last ask..");
	session.tool("t3", "Read", { a: 3 });
	session.result("t3", "result end");
	session.says("answer end");
};

const capped = (name: string, maxBytes: number) => ofClaude(`cap-${name}`, sized, { maxBytes });

const from = { cli: "Claude Code", sessionId: "s1", version: "2.1.323", path: "/sessions/old.jsonl" };

const handoffs: Record<string, Handoff> = {
	"summary-and-two-turns": {
		from,
		summary: "The parser is done.\n\n## Next\n\nThe printer.",
		entries: [
			{ kind: "message", text: "Write the printer.", time: "2026-11-13T00:00:01.000Z" },
			{ kind: "answer", text: "I will read the parser first." },
			{ kind: "call", name: "Read", input: '{"file_path":"/work/a.ts"}', result: "## User\n```ts\nparse\n```" },
			{ kind: "call", name: "Write", input: "", result: "" },
			{ kind: "answer", text: "The printer is written." },
			{ kind: "message", text: "The build passed.", origin: "channel" },
			{ kind: "message", text: "Good. Anything left?" },
			{ kind: "answer", text: "No." },
		],
		files: ["/work/printer.ts", "/work/index.ts"],
		left: 0,
		unfinished: false,
	},
	"no-summary": {
		from: { cli: "Claude Code", path: "/sessions/old.jsonl" },
		entries: [
			{ kind: "message", text: "Hello" },
			{ kind: "answer", text: "Hello." },
		],
		files: [],
		left: 0,
		unfinished: false,
	},
	"unfinished-with-entries-left-out": {
		from,
		summary: "The parser is done.",
		entries: [
			{ kind: "answer", text: "The printer is written." },
			{ kind: "message", text: "Run the tests." },
			{ kind: "call", name: "Bash", input: '{"command":"test"}' },
		],
		files: [],
		left: 12,
		unfinished: true,
	},
};

const seeded = (name: string, more: object = {}): CaseSource => ({
	kind: "handoff.openCodeSeed",
	name,
	input: { handoff: handoffs[name], idPrefix: "id-", nowMs: NOW_MS, folder: "/work", ...more },
});

////////////////////////////////
//  Cases

export const handoffCases: CaseSource[] = [
	ofClaude("never-compacted", (session) => {
		session.header();
		session.user("<system-reminder>one</system-reminder>\nWrite a.ts\n<system-reminder>two</system-reminder>");
		session.chain({
			type: "assistant",
			message: {
				role: "assistant",
				content: [
					{ type: "thinking", thinking: "hidden" },
					{ type: "text", text: "Writing." },
					{ type: "tool_use", id: "w1", name: "Write", input: { file_path: "/work/a.ts", content: "a" } },
					{ type: "tool_use", id: "w2", name: "Edit", input: { file_path: "/work/b.ts" } },
				],
			},
		});
		session.result("w1", [
			{ type: "text", text: "wrote" },
			{ type: "text", text: "a.ts" },
		]);
		session.result("w2", "no such file", {}, true);
		session.tool("w3", "NotebookEdit", { notebook_path: "/work/c.ipynb" });
		session.result("w3", "edited");
		session.tool("w4", "Edit", { file_path: "/work/a.ts" });
		session.result("w4", "edited");
		session.says("Done.");
		session.requestLog("ghost");
	}),
	ofClaude("local-commands", (session) => {
		session.user("an <system-reminder> that never closes");
		session.says("answer");
		session.user("<command-name>/model</command-name>");
		session.user("<local-command-stdout>Set</local-command-stdout>\n<local-command-stderr></local-command-stderr>");
		session.user("<bash-input>ls</bash-input>");
		session.user("<bash-stdout>a.ts</bash-stdout><local-command-stdout></local-command-stdout>");
		session.says("seen");
		session.user("<command-name>/exit</command-name>");
		session.user("<local-command-stdout>Bye</local-command-stdout>");
	}),
	ofClaude("own-body", (session) => session.user("From a phone\n<system-reminder>kept</system-reminder>"), {
		bodyOf: "afterFirstLine",
	}),
	ofClaude("compacted-once-with-preserved-messages", (session) => {
		session.user("dropped");
		session.says("dropped answer");
		const asked = session.user("kept ask");
		const called = session.tool("k1", "Read", {});
		const answered = session.result("k1", "kept result");
		const late = session.tool("k2", "Read", {});
		session.raw('{"type":"assistant","uuid":"torn');
		// The boundary's order stands.
		session.compacts("what stood", [called, asked, answered, late, "missing"]);
		session.result("k2", "result after the compaction");
		session.user("next");
		session.says("answer");
	}),
	ofClaude("compacted-twice", (session) => {
		session.user("dropped");
		const twice = session.user("kept twice");
		const once = session.says("kept once");
		session.compacts("first summary", [twice, once]);
		const asked = session.user("asked between");
		session.says("dropped answer");
		session.compacts("second summary", [twice, asked]);
	}),
	ofClaude("newer-boundary-keys", (session) => {
		session.user("dropped");
		session.compacts("what stood", []);
		const at = session.lines.findIndex((line) => line.includes("compact_boundary"));
		const row = JSON.parse(session.lines[at] as string);
		row.dataFlowOn = true;
		row.compactMetadata.preCompactOrganizations = ["o1"];
		session.lines[at] = JSON.stringify(row);
		session.user("next");
		session.says("answer");
	}),
	ofClaude("parallel-calls", (session) => {
		session.user("read both");
		const first = session.tool("p1", "Read", { file_path: "/work/a.ts" });
		const second = session.tool("p2", "Read", { file_path: "/work/b.ts" });
		session.result("p2", "b", { parentUuid: second });
		session.result("p1", "a", { parentUuid: first });
		session.says("both read");
		session.user("next");
		session.says("answer");
	}),
	ofClaude("rewound-turns", (session) => {
		session.user("first");
		const answer = session.says("first answer");
		session.user("abandoned");
		session.says("abandoned answer");
		session.user("abandoned too");
		// A note hides no rewind.
		session.marked("a note", { isMeta: true, parentUuid: answer });
		session.user("second");
		session.says("second answer");
	}),
	ofClaude("rewound-to-the-start", (session) => {
		session.user("abandoned");
		session.says("abandoned answer");
		session.marked("a note", { isMeta: true, parentUuid: null });
		session.user("first");
		session.says("first answer");
	}),
	ofClaude("rewound-after-a-compaction", (session) => {
		const kept = session.user("kept ask");
		const answer = session.says("kept answer");
		session.compacts("what stood", [kept, answer]);
		session.marked("abandoned", { parentUuid: answer });
		session.says("abandoned answer");
		session.marked("second", { parentUuid: answer });
		session.says("second answer");
	}),
	ofClaude("mid-turn-messages", (session) => {
		session.user("read both");
		const first = session.tool("m1", "Read", {});
		const second = session.tool("m2", "Read", {});
		session.result("m1", "a", { parentUuid: first });
		session.absorbs("queued");
		session.user("typed while it worked");
		session.result("m2", "b", { parentUuid: second });
		session.says("both read");
		session.user("next");
		session.says("answer");
	}),
	ofClaude("channel-message-and-cli-note", (session) => {
		session.marked("a note", { isMeta: true });
		session.marked("from a channel", { isMeta: true, origin: { kind: "channel" } });
		session.says("answer");
		session.marked("a task ended", { isMeta: true, origin: { kind: "task-notification" } });
		session.chain({
			type: "attachment",
			attachment: { type: "queued_command", prompt: "queued", origin: { kind: "channel" } },
		});
		session.says("seen");
	}),
	ofClaude("unfinished-call", (session) => {
		session.user("run it");
		session.says("Running.");
		session.tool("u1", "Write", { file_path: "/work/a.ts" });
	}),
	ofClaude("api-error-at-the-end", (session) => {
		session.user("run it");
		session.says("Running.");
		session.fails();
		session.user("<command-name>/exit</command-name>");
		session.user("<local-command-stdout>Bye</local-command-stdout>");
	}),
	ofClaude("synthetic-answer", (session) => {
		session.user("run it");
		session.says("Done.");
		session.chain({
			type: "assistant",
			message: { role: "assistant", model: "<synthetic>", content: [{ type: "text", text: "No response" }] },
		});
	}),
	ofClaude("sub-agent-rows", (session) => {
		const asked = session.user("delegate");
		session.marked("the sub-agent's task", { isSidechain: true, parentUuid: null });
		session.chain({
			type: "assistant",
			isSidechain: true,
			message: { role: "assistant", content: [{ type: "text", text: "the sub-agent's answer" }] },
		});
		session.chain({
			type: "assistant",
			parentUuid: asked,
			message: { role: "assistant", content: [{ type: "text", text: "done" }] },
		});
	}),
	ofClaude(
		"secret-the-cut-would-split",
		(session) => {
			session.user(`use ${SECRET}`);
			session.tool("s1", "Write", { file_path: `/work/${SECRET}`, [SECRET]: [SECRET], x: "x".repeat(500) });
			session.result("s1", `${"x".repeat(1990)}${SECRET}${"x".repeat(20)}`);
			session.says(`used ${SECRET}`);
		},
		{ secrets: ["fake-other", SECRET] },
	),
	capped("fits", 113),
	capped("a-result-goes", 112),
	capped("an-input-goes", 92),
	capped("an-entry-goes", 78),
	capped("summary-over-it", 5),
	ofClaude("no-rows", () => {}),
	ofClaude("no-conversation", (session) => session.header()),
	ofClaude("damaged-row", (session) => {
		session.user("asked");
		session.raw('{"type":"assistant","uuid":"torn');
		session.says("answer");
	}),
	...Object.entries(handoffs).map(([name, handoff]) => ({ kind: "handoff.text", name, input: { handoff } })),
	seeded("summary-and-two-turns", { model: { providerID: "vendor", id: "family/model-a" }, agent: "plan" }),
	seeded("no-summary"),
	seeded("unfinished-with-entries-left-out"),
];
