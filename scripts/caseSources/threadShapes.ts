// Thread shape round-trip cases.

import type { CaseSource } from "../caseAdapter";

const thread = (shape: string, values: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `thread-${shape}`,
	input: { set: "thread", shape, texts: values.map((value) => JSON.stringify(value)) },
});

const threadEvent = (shape: string, values: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `threadEvent-${shape}`,
	input: { set: "threadEvent", shape, texts: values.map((value) => JSON.stringify(value)) },
});

const history = (shape: string, values: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `history-${shape}`,
	input: { set: "history", shape, texts: values.map((value) => JSON.stringify(value)) },
});

const slots = { note: { any: [1] } };
const source = { cli: "Claude Code", path: "/sessions/old.jsonl" };
const notice = { kind: "outputCut" };
const cost = { usd: 0.01, estimated: false };
const tokens = { input: 3, output: 5 };
const producer = { entry: "e1", label: "Main", kind: "openrouter", model: "m" };
const read = { kind: "read", file: "/work/a.ts", from: 0, to: 4 };
const written = { kind: "written", files: ["/work/a.ts"] };
const resource = { kind: "resource", key: "k" };
const held = { kind: "held", file: "/work/a.ts", tags: ["t"] };
const call = { kind: "call", index: 0, tool: "Bash", arguments: "{}" };
const text = { kind: "text", text: "hi" };
const thought = { kind: "thought", type: "summary" };
const coverage = {
	runs: ["r1"],
	steps: [{ runId: "r1", stepId: "s1" }],
	messages: [{ runId: "r1", messageId: "m1" }],
	affectedRuns: [],
	elided: [],
};
const head = { id: "e1", at: 1 };
const inRun = { ...head, runId: "r1" };
const message = { kind: "message", ...head, text: "hi" };
const step = { kind: "step", ...inRun, producer, parts: [] };
const usage = { kind: "usage", ...head };
const turnEnd = { kind: "turnEnd", ...inRun, outcome: "done" };
const noticeEntry = { kind: "notice", ...inRun, notice };
const skipped = { kind: "skipped", ...inRun, entry: "e1", label: "Main", reason: "credit" };
const summary = { kind: "summary", ...head, text: "sum", covers: coverage };
const rotation = { kind: "rotation", ...inRun, covers: coverage };
const restoredRead = {
	kind: "restoredRead",
	...head,
	summary: "s1",
	callId: "c1",
	tool: "Bash",
	arguments: "{}",
	text: "t",
	isError: false,
};
const rewind = { kind: "rewind", ...head, entry: "m1", runs: ["r1"] };
const redo = { kind: "redo", ...head, rewind: "w1" };
const cut = { kind: "cut", ...head, mode: "clear", through: "m1" };
const uncut = { kind: "uncut", ...head, cut: "c1" };
const custom = { kind: "custom", ...head, owner: "o", payload: { a: 1 } };
const damaged = { kind: "damaged", value: message };
const unknown = { kind: "voiceNote", clip: "a.ogg" };

const emptyThread = { version: 1, id: "t1", title: "T", createdAt: 1, lastActivity: 1, runs: [], entries: [] };

const filledThread = {
	...emptyThread,
	titledBy: "person",
	model: "m",
	effort: "low",
	branchedFrom: { thread: "t0", entry: "e0", root: "r0" },
	convertedFrom: source,
	runs: [{ id: "r1", startedAt: 2, slots }],
	entries: [
		{ ...message, runId: "r1", slots },
		unknown,
		{ kind: "step", id: "s1", at: 1, runId: "r1", parts: "oops" },
		damaged,
		{ kind: "damaged", value: "not an object" },
		{ kind: "step", id: "s2", at: 2, runId: "r1", producer, parts: [{ ...call, slots }] },
	],
	slots,
};

const eventMessage = { kind: "message", id: "m1", at: 1, text: "hi" };

const emptyCoverage = { runs: [], steps: [], messages: [], affectedRuns: [], elided: [] };
const historyCall = { kind: "call", index: 0, tool: "Bash", arguments: "{}", result: "", isError: false };
const historyRead = { id: "r1", callId: "c1", tool: "Bash", arguments: "{}", text: "t", isError: false };
const historyRun = {
	runId: "r1",
	messages: [
		{ after: "s1", messages: [{ id: "m1", text: "hi" }] },
		{ last: true, messages: [{ id: "m2", text: "bye" }] },
	],
	steps: [
		{
			id: "s1",
			producer: { model: "m", host: "h" },
			parts: [{ ...historyCall, effect: read }],
			thoughtsRetired: true,
		},
	],
};

export const threadShapeCases: CaseSource[] = [
	thread("Slots", [{}, slots, { "": null }, [], "x"]),
	thread("StepTokens", [
		{ input: 0, output: 0 },
		{ input: 1, output: 2, cached: 3 },
		{ input: 1, output: 2, extra: true },
		{ input: 1 },
		{ input: 1, output: "2" },
	]),
	thread("StepProducer", [
		producer,
		{ ...producer, plan: "go", host: "h" },
		{ ...producer, extra: 1 },
		{ entry: "e1", label: "Main", kind: "openrouter" },
		{ ...producer, kind: "other" },
	]),
	thread("CallEffect", [
		read,
		{ ...read, whole: true, hash: "h", scope: "s" },
		{ ...written, views: [{ file: "f", hash: "h", whole: true }], scope: "s" },
		resource,
		{ ...held, scope: "s" },
		{ kind: "moved", file: "f" },
	]),
	thread("CallStatus", ["ok", "cancelled", "unknown", "fine"]),
	thread("StoredCall", [
		call,
		{
			...call,
			wireId: "w",
			input: { a: 1 },
			status: "ok",
			effect: read,
			output: "out",
			error: { code: "E", message: "m", fix: "f" },
			result: { text: "t", isError: false },
			slots,
		},
		{ ...call, extra: 1 },
		{ kind: "call", index: 0, tool: "Bash" },
		{ ...call, index: -1 },
	]),
	thread("StepPart", [
		text,
		thought,
		call,
		{
			...thought,
			segments: [{ kind: "content", text: "c" }],
			opaque: "o",
			id: "i",
			format: "f",
			index: 0,
			anchor: "a",
		},
		{ kind: "image", text: "x" },
	]),
	thread("CoveredStep", [
		{ runId: "r1", stepId: "s1" },
		{ runId: "r1", stepId: "s1", extra: 1 },
		{ runId: "r1" },
		{ runId: 1, stepId: "s1" },
	]),
	thread("CoveredMessage", [
		{ runId: "r1", messageId: "m1" },
		{ runId: "r1", messageId: "m1", extra: 1 },
		{ runId: "r1" },
		{ runId: 1, messageId: "m1" },
	]),
	thread("Coverage", [
		{ runs: [], steps: [], messages: [], affectedRuns: [], elided: [] },
		{ ...coverage, elided: ["c1"] },
		{ ...coverage, extra: 1 },
		{ runs: [], steps: [], messages: [], affectedRuns: [] },
		{ ...coverage, runs: "r1" },
	]),
	thread("RunEnd", ["done", "lost", "stopped", "schemaFailed", "ended"]),
	thread("TurnOutcome", ["done", "parked", "schemaFailed", "lost"]),
	thread("ThreadRun", [
		{ id: "r1", startedAt: 1 },
		{
			id: "r1",
			model: "m",
			effort: "low",
			startedAt: 1,
			liveAt: 2,
			stopRequestedAt: 3,
			settledAt: 4,
			end: "done",
			from: "r0",
			slots,
		},
		{ id: "r1", startedAt: 1, extra: 1 },
		{ id: "r1" },
		{ id: "r1", startedAt: 1, end: "ended" },
	]),
	thread("MessageEntry", [
		message,
		{
			...message,
			runId: "r1",
			files: "a.ts",
			note: "n",
			startsRun: true,
			taken: { after: "s1" },
			withdrawn: true,
			slots,
		},
		{ ...message, extra: 1 },
		{ kind: "message", id: "m1", at: 1 },
		{ ...message, withdrawn: false },
	]),
	thread("StepEntry", [
		step,
		{ ...step, finish: "stop", tokens, cost, generation: "g", thoughtsRetired: true },
		{ ...step, extra: 1 },
		{ ...step, parts: "oops" },
		{ kind: "step", ...inRun, parts: [] },
	]),
	thread("UsageEntry", [
		usage,
		{
			...usage,
			runId: "r1",
			tokens,
			cost,
			model: "m",
			finish: "stop",
			provider: "p",
			generation: "g",
			purpose: "title",
		},
		{ ...usage, extra: 1 },
		{ ...usage, purpose: "other" },
	]),
	thread("TurnEndEntry", [
		turnEnd,
		{ ...turnEnd, answer: { a: 1 }, question: "q", issues: ["i"], last: "l" },
		{ ...turnEnd, extra: 1 },
		{ ...turnEnd, outcome: "parked" },
		{ ...turnEnd, outcome: "lost" },
	]),
	thread("NoticeEntry", [
		noticeEntry,
		{
			...noticeEntry,
			notice: {
				...notice,
				status: 500,
				message: "m",
				reasons: ["r"],
				limit: 1,
				reset: "s",
				resetsAt: 2,
				nextTryAt: 3,
				model: "m",
				entry: "e1",
			},
		},
		{ ...noticeEntry, extra: 1 },
		{ kind: "notice", ...inRun },
		{ kind: "notice", ...inRun, notice: { kind: "ended" } },
	]),
	thread("SkippedEntry", [
		skipped,
		{ ...skipped, stepId: "s1" },
		{ ...skipped, extra: 1 },
		{ ...skipped, reason: "paused" },
		{ ...skipped, reason: "other" },
	]),
	thread("SummaryEntry", [
		summary,
		{ ...summary, runId: "r1", after: "e0", tokens, cost },
		{ ...summary, extra: 1 },
		{ kind: "summary", ...head, text: "sum" },
	]),
	thread("RotationEntry", [
		rotation,
		{ ...rotation, after: "e0" },
		{ ...rotation, extra: 1 },
		{ kind: "rotation", ...head, covers: coverage },
	]),
	thread("RestoredReadEntry", [
		restoredRead,
		{ ...restoredRead, effect: read },
		{ ...restoredRead, extra: 1 },
		{ kind: "restoredRead", ...head, summary: "s1", callId: "c1", tool: "Bash", arguments: "{}" },
		{ ...restoredRead, isError: "no" },
	]),
	thread("RewindEntry", [
		rewind,
		{ ...rewind, slots },
		{ ...rewind, extra: 1 },
		{ kind: "rewind", ...head, entry: "m1" },
	]),
	thread("RedoEntry", [redo, { ...redo, extra: 1 }, { kind: "redo", ...head }, { ...redo, kind: "rewind" }]),
	thread("CutSummary", [{ text: "t" }, { text: "t", tokens, cost }, { text: "t", extra: 1 }, { tokens }]),
	thread("CutEntry", [
		cut,
		{ ...cut, runId: "r1", summary: { text: "t", tokens, cost } },
		{ ...cut, extra: 1 },
		{ ...cut, mode: "trim" },
	]),
	thread("UncutEntry", [uncut, { ...uncut, extra: 1 }, { kind: "uncut", ...head }]),
	thread("CustomEntry", [
		custom,
		{ ...custom, extra: 1 },
		{ ...custom, payload: null },
		{ kind: "custom", ...head, payload: { a: 1 } },
	]),
	thread("DamagedEntry", [
		{ kind: "damaged", value: {} },
		damaged,
		{ ...damaged, extra: 1 },
		{ kind: "damaged", value: "oops" },
		{ kind: "damaged" },
	]),
	thread("KnownEntry", [
		message,
		step,
		usage,
		turnEnd,
		noticeEntry,
		skipped,
		summary,
		rotation,
		restoredRead,
		rewind,
		redo,
		cut,
		uncut,
		custom,
		damaged,
		unknown,
	]),
	thread("RawEntry", [{}, unknown, { a: [1] }, [], "x"]),
	thread("Entry", [
		message,
		unknown,
		{ kind: "step", id: "s1", at: 1, runId: "r1", parts: "oops" },
		damaged,
		{ kind: "damaged", value: "not an object" },
		"oops",
	]),
	thread("Thread", [
		emptyThread,
		filledThread,
		{ ...emptyThread, extra: 1 },
		{ ...emptyThread, version: 2 },
		{ ...emptyThread, entries: ["oops"] },
	]),
	threadEvent("RestoredRead", [
		{
			id: "r1",
			callId: "c1",
			tool: "Bash",
			arguments: "{}",
			text: "t",
			isError: false,
		},
		{
			id: "r1",
			callId: "c1",
			tool: "Bash",
			arguments: "{}",
			text: "t",
			isError: false,
			effect: read,
		},
		{ id: "r1", callId: "c1", tool: "Bash", arguments: "{}", text: "t", isError: false, extra: 1 },
		{ id: "r1", callId: "c1", arguments: "{}", text: "t", isError: false },
	]),
	threadEvent("TitleFence", [
		{ first: "m1", moves: 0 },
		{ first: "m1", moves: 2, extra: 1 },
		{ first: "m1" },
		{ first: "m1", moves: -1 },
	]),
	threadEvent("SlotHolder", [
		{ kind: "thread" },
		{ kind: "run", id: "r1" },
		{ kind: "entry", id: "m1" },
		{ kind: "call", runId: "r1", stepId: "s1", index: 0 },
	]),
	threadEvent("ThreadEvent", [
		eventMessage,
		{ kind: "messagePrepared", message: "m1" },
		{ kind: "messageBound", message: "m1", runId: "r1", startsRun: true },
		{ kind: "messageTaken", message: "m1" },
		{ kind: "messageWithdrawn", message: "m1" },
		{ kind: "runStarted", id: "r1", at: 1, model: "m", effort: "low", slots },
		{ kind: "runLive", runId: "r1", at: 2 },
		{ kind: "stopRequested", runId: "r1", at: 3 },
		{ kind: "runSettled", runId: "r1", at: 4, end: "done" },
		{ kind: "stepEnded", id: "s1", runId: "r1", at: 5, producer, parts: [] },
		{
			kind: "toolResult",
			runId: "r1",
			stepId: "s1",
			index: 0,
			input: { a: 1 },
			status: "ok",
			effect: read,
			result: { text: "", isError: false },
		},
		{
			kind: "summary",
			id: "s1",
			runId: "r1",
			at: 1,
			text: "sum",
			covers: coverage,
			restored: [],
			retired: [],
		},
		{ kind: "rotation", id: "r1", runId: "r1", at: 1, covers: coverage },
		{ kind: "thoughtsRetired", runId: "r1", steps: [] },
		{ kind: "usage", id: "u1", runId: "r1", at: 1, tokens, cost, model: "m", purpose: "summary" },
		{ kind: "notice", id: "n1", runId: "r1", at: 1, notice },
		{ kind: "skipped", id: "k1", runId: "r1", at: 1, entry: "e1", label: "Main", reason: "credit" },
		{ kind: "turnEnd", id: "t1", runId: "r1", at: 1, outcome: "parked", question: "q" },
		{ kind: "rewind", id: "w1", at: 1, entry: "m1", runs: ["r1"], slots },
		{ kind: "redo", id: "d1", at: 1, rewind: "w1" },
		{ kind: "cut", id: "c1", at: 1, mode: "compact", through: "m1", summary: { text: "t" } },
		{ kind: "uncut", id: "u1", at: 1, cut: "c1" },
		{ kind: "titled", title: "T", by: "model", fence: { first: "m1", moves: 0 } },
		{ kind: "configured", model: "m", effort: "high" },
		{ kind: "custom", id: "c1", runId: "r1", at: 1, owner: "o", payload: null },
		{ kind: "slots", on: { kind: "thread" }, name: "note", value: { a: 1 } },
		{ kind: "slots", on: { kind: "run", id: "r1" }, name: "note" },
		{ kind: "slots", on: { kind: "entry", id: "m1" }, name: "note", value: null },
		{ kind: "slots", on: { kind: "call", runId: "r1", stepId: "s1", index: 0 }, name: "note", value: 2 },
		unknown,
	]),
	threadEvent("ThreadRefusal", ["unknownRun", "damaged", "stale", "unknown_run", "other"]),
	threadEvent("ReplaySkip", [
		{ at: 0, why: "refused", refusal: "unknownRun" },
		{ at: 1, why: "unknownKind" },
		{ at: 2, why: "malformed" },
	]),
	threadEvent("Replayed", [
		{ thread: emptyThread, skipped: [] },
		{
			thread: filledThread,
			skipped: [
				{ at: 0, why: "unknownKind" },
				{ at: 1, why: "refused", refusal: "stale" },
			],
		},
	]),
	history("HistoryCall", [historyCall, { ...historyCall, wireId: "w", effect: read }]),
	history("HistoryPart", [
		{ ...text, phase: "final" },
		{
			...thought,
			segments: [{ kind: "content", text: "c" }],
			opaque: "o",
			id: "i",
			format: "f",
			index: 0,
			anchor: "a",
		},
		{ ...historyCall, effect: read },
	]),
	history("HistoryStep", [
		{ id: "s1", producer: { model: "m" }, parts: [] },
		{
			id: "s1",
			producer: { model: "m", host: "h" },
			parts: [{ ...text, phase: "final" }],
			thoughtsRetired: true,
		},
	]),
	history("HistoryMessages", [
		{ messages: [{ id: "m1", text: "hi" }] },
		{ after: "s1", messages: [{ id: "m1", text: "hi" }] },
		{ last: true, messages: [{ id: "m2", text: "bye" }] },
	]),
	history("HistoryRun", [{ runId: "r1", messages: [], steps: [] }, historyRun]),
	history("HistoryRead", [historyRead, { ...historyRead, effect: read }]),
	history("History", [
		{ runs: [], covers: emptyCoverage, restored: [] },
		{
			runs: [historyRun],
			summary: { id: "s1", text: "sum" },
			covers: coverage,
			restored: [{ ...historyRead, effect: read }],
			head: "e1",
		},
	]),
];
