// A conversation record as a handoff.

import type { CallEffect, StepPart } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { CaseSource } from "../caseAdapter";
import {
	bound,
	call,
	cut,
	joined,
	NO_COVER,
	opened,
	ran,
	read,
	result,
	rewind,
	runs,
	said,
	settled,
	step,
	summary,
	text,
} from "./threadKit";

////////////////////////////////
//  Helpers

const handoff = (name: string, events: ThreadEvent[], rest: { path?: string; maxBytes?: number } = {}): CaseSource => ({
	kind: "thread.handoff",
	name: `handoff-${name}`,
	input: { events, ...rest },
});

const thought: StepPart = { kind: "thought", type: "reasoning", segments: [{ kind: "content", text: "hm" }] };

const wrote = (files: string[]): CallEffect => ({ kind: "written", files });

/** Run 1 answers in two steps around a joined message, then run 2. */
const TALK: ThreadEvent[] = [
	...opened(1, 1),
	step("r1", "s1", 2, [thought, text("Looking."), call(0), text(""), call(1, "write")]),
	result("r1", "s1", 0),
	...joined("j1", "r1", 3),
	{ kind: "messageTaken", message: "j1", after: "s1" },
	step("r1", "s2", 4, [text("Done.")]),
	settled("r1", 5),
	...ran(2, 10),
];

////////////////////////////////
//  Cases

export const handoffCases: CaseSource[] = [
	handoff("a-run-is-its-messages-text-and-calls-in-sent-order", TALK),
	handoff("the-path-is-named-when-given", ran(1, 1), { path: "/s/t1.json" }),
	handoff("an-empty-record-is-refused", []),
	handoff("a-message-no-run-took-is-not-handed-over", [said("m1", 1)]),
	handoff("a-correction-is-not-handed-over", [
		...opened(1, 1),
		step("r1", "s1", 2, [text("It is good.")]),
		{ kind: "message", id: "j1", at: 3, engine: true, text: "Not JSON." },
		bound("j1", "r1", false),
		{ kind: "messageTaken", message: "j1", after: "s1" },
		step("r1", "s2", 4, [text("{}")]),
		settled("r1", 5),
	]),
	handoff("a-working-run-is-unfinished", [...ran(1, 1), ...opened(2, 10), step("r2", "s2", 11)]),
	handoff("a-stopped-run-is-unfinished", [...opened(1, 1), step("r1", "s1", 2), settled("r1", 3, "stopped")]),
	handoff("a-parked-runs-question-closes-it", [
		...opened(1, 1),
		step("r1", "s1", 2, [call(0, "ask")]),
		result("r1", "s1", 0),
		{ kind: "turnEnd", id: "e1", runId: "r1", at: 3, outcome: "parked", question: "Which one?" },
		settled("r1", 4, "parked"),
	]),
	handoff("the-summary-and-its-restored-reads-lead", [
		...ran(1, 1),
		...opened(2, 10),
		summary("x1", "r2", 11, { covers: runs("r1"), restored: [read("d1")] }),
		step("r2", "s2", 12),
		settled("r2", 13),
	]),
	handoff("a-cut-leaves-out-what-is-above-it", [...ran(1, 1), ...ran(2, 10), cut("c1", 20, "r1", "Above the cut.")]),
	handoff("a-rewound-run-gives-no-entry-file-or-question", [
		...ran(1, 1),
		...opened(2, 10),
		step("r2", "s2", 11, [call(0, "write")]),
		result("r2", "s2", 0, { effect: wrote(["b"]) }),
		{ kind: "turnEnd", id: "e2", runId: "r2", at: 12, outcome: "parked", question: "Which one?" },
		settled("r2", 13, "parked"),
		rewind("w1", 20, "m2", "r2"),
	]),
	handoff("an-elided-result-is-empty", [
		...opened(1, 1),
		step("r1", "s1", 2, [call(0), call(1)]),
		result("r1", "s1", 0),
		result("r1", "s1", 1),
		{ kind: "rotation", id: "o1", runId: "r1", at: 3, covers: { ...NO_COVER, elided: ["s1/0"] } },
		settled("r1", 4),
	]),
	handoff("written-files-are-listed-once-and-a-failed-write-is-not", [
		...opened(1, 1),
		step("r1", "s1", 2, [call(0, "write"), call(1, "write"), call(2, "write"), call(3)]),
		result("r1", "s1", 0, { effect: wrote(["b", "a"]) }),
		result("r1", "s1", 1, { effect: wrote(["a", "c"]) }),
		result("r1", "s1", 2, { effect: wrote(["d"]), status: "failed", result: { text: "no", isError: true } }),
		result("r1", "s1", 3, { effect: { kind: "read", file: "e", from: 1, to: 2 } }),
		settled("r1", 3),
	]),
	handoff("over-the-cap-the-oldest-results-go-then-the-oldest-inputs", [...TALK, ...ran(3, 20)], { maxBytes: 36 }),
	handoff("further-over-it-the-oldest-entries-are-left-out", [...TALK, ...ran(3, 20)], { maxBytes: 12 }),
	handoff("an-imported-run-hands-over-like-any-other", [
		{ kind: "runStarted", id: "r1", at: 1, source: { cli: "Other", sessionId: "abc", path: "/s/abc.jsonl" } },
		...opened(1, 1).slice(1),
		step("r1", "s1", 2, [text("Looking."), call(0, "Read")]),
		result("r1", "s1", 0),
		settled("r1", 3),
	]),
];
