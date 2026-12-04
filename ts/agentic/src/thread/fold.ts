// What a conversation record sends to a model.

import type {
	History,
	HistoryMessages,
	HistoryPart,
	HistoryRead,
	HistoryRun,
	HistoryStep,
} from "@nyaaai/contract/shapes/history";
import type { Turn, TurnPart } from "@nyaaai/contract/shapes/step";
import type { Coverage, KnownEntry, MessageEntry, StepEntry, Thread } from "@nyaaai/contract/shapes/thread";
import { resultElided, resultUnknown, stateNote } from "../prompts";
import { callKey, knownEntries, rewoundRuns, workingRun } from "./entries";

////////////////////////////////
//  Interfaces & Types

interface Standing {
	head?: string;
	summary?: { id: string; text: string };
	covers: Coverage;
}

type Place = Pick<HistoryMessages, "after" | "last">;

////////////////////////////////
//  Functions & Helpers

/** The summary and coverage that hold, each planned on the one before it. */
function standingOf(entries: readonly KnownEntry[], rewound: ReadonlySet<string>): Standing {
	const standing: Standing = { covers: { runs: [], steps: [], messages: [], affectedRuns: [], elided: [] } };
	for (const entry of entries) {
		if (entry.kind !== "summary" && entry.kind !== "rotation") continue;
		if (entry.after !== standing.head) continue;
		if (entry.covers.affectedRuns.some((run) => rewound.has(run))) continue;
		standing.head = entry.id;
		standing.covers = entry.covers;
		if (entry.kind === "summary") standing.summary = { id: entry.id, text: entry.text };
	}
	return standing;
}

function byRun<T extends { runId: string }>(pairs: readonly T[], id: (pair: T) => string) {
	const held = new Map<string, Set<string>>();
	for (const pair of pairs) held.set(pair.runId, (held.get(pair.runId) ?? new Set<string>()).add(id(pair)));
	return (runId: string, entry: string): boolean => held.get(runId)?.has(entry) === true;
}

/** Files, the state note, then the person's text. */
function messageText(entry: MessageEntry): string {
	const blocks: string[] = [];
	if (entry.files !== undefined && entry.files.length > 0) blocks.push(entry.files);
	if (entry.note !== undefined) blocks.push(stateNote({ state: entry.note }));
	blocks.push(entry.text);
	return blocks.join("\n\n");
}

/** Null leaves the message out. */
function placeOf(entry: MessageEntry, working: string | undefined): Place | null {
	if (entry.startsRun === true) return {};
	if (entry.taken !== undefined) return entry.taken.after === undefined ? {} : { after: entry.taken.after };
	return entry.runId === working ? null : { last: true };
}

function historyStep(entry: StepEntry): HistoryStep {
	return {
		id: entry.id,
		producer: {
			model: entry.producer.model,
			...(entry.producer.host === undefined ? {} : { host: entry.producer.host }),
		},
		parts: entry.parts.map((part): HistoryPart => {
			if (part.kind !== "call") return part;
			const { result } = part;
			return {
				kind: "call",
				index: part.index,
				...(part.wireId === undefined || part.wireId.length === 0 ? {} : { wireId: part.wireId }),
				tool: part.tool,
				arguments: part.arguments,
				result: result?.text ?? resultUnknown,
				isError: result === undefined || result.isError,
				...(part.effect === undefined ? {} : { effect: part.effect }),
			};
		}),
		...(entry.thoughtsRetired === true ? { thoughtsRetired: true as const } : {}),
	};
}

/** Rewound runs and covered history stay out. A join the working run has not taken waits. */
export function historyOf(thread: Thread): History {
	const rewound = rewoundRuns(thread);
	const entries = knownEntries(thread);
	const standing = standingOf(entries, rewound);
	const { covers } = standing;
	const coveredRuns = new Set(covers.runs);
	const coveredStep = byRun(covers.steps, (step) => step.stepId);
	const coveredMessage = byRun(covers.messages, (message) => message.messageId);
	const hidden = (runId: string) => rewound.has(runId) || coveredRuns.has(runId);
	const working = workingRun(thread)?.id;
	const runs = new Map<string, HistoryRun>();
	const runOf = (runId: string): HistoryRun => {
		const known = runs.get(runId);
		if (known !== undefined) return known;
		const run: HistoryRun = { runId, messages: [], steps: [] };
		runs.set(runId, run);
		return run;
	};
	const restored: HistoryRead[] = [];
	for (const entry of entries) {
		if (entry.kind === "message") {
			const { runId } = entry;
			if (runId === undefined || entry.withdrawn === true) continue;
			const place = placeOf(entry, working);
			if (place === null || hidden(runId) || coveredMessage(runId, entry.id)) continue;
			const { messages } = runOf(runId);
			const last = messages.at(-1);
			const said = { id: entry.id, text: messageText(entry) };
			if (last !== undefined && last.after === place.after && last.last === place.last) last.messages.push(said);
			else messages.push({ ...place, messages: [said] });
		}
		if (entry.kind === "step") {
			if (hidden(entry.runId) || coveredStep(entry.runId, entry.id)) continue;
			runOf(entry.runId).steps.push(historyStep(entry));
		}
		if (entry.kind === "restoredRead") {
			if (entry.summary !== standing.summary?.id) continue;
			if (entry.runId !== undefined && rewound.has(entry.runId)) continue;
			restored.push({
				id: entry.id,
				callId: entry.callId,
				tool: entry.tool,
				arguments: entry.arguments,
				text: entry.text,
				isError: entry.isError,
				...(entry.effect === undefined ? {} : { effect: entry.effect }),
			});
		}
	}
	return {
		runs: [...runs.values()],
		...(standing.summary === undefined ? {} : { summary: standing.summary }),
		covers,
		restored,
		...(standing.head === undefined ? {} : { head: standing.head }),
	};
}

const userTurn = (part: HistoryMessages): Turn => ({
	role: "user",
	text: part.messages.map((message) => message.text).join("\n\n"),
});

function runTurns(run: HistoryRun, elided: ReadonlySet<string>, thoughts: boolean): Turn[] {
	const steps = new Set(run.steps.map((step) => step.id));
	const leads = (part: HistoryMessages) => part.after === undefined && part.last !== true;
	const turns = run.messages.filter(leads).map(userTurn);
	for (const step of run.steps) {
		turns.push(stepTurn(step, elided, thoughts));
		for (const part of run.messages) if (part.after === step.id) turns.push(userTurn(part));
	}
	for (const part of run.messages)
		if (!leads(part) && (part.after === undefined || !steps.has(part.after))) turns.push(userTurn(part));
	return turns;
}

/** Messages follow the step that took them. One whose step is gone trails its run. */
export function turnsOf(runs: readonly HistoryRun[], elided: ReadonlySet<string>, thoughts: boolean): Turn[] {
	return runs.flatMap((run) => runTurns(run, elided, thoughts));
}

/** Each call with its result. `elided` names calls by `callKey`. */
export function stepTurn(step: HistoryStep, elided: ReadonlySet<string>, thoughts: boolean): Turn {
	const sent = thoughts && step.thoughtsRetired !== true;
	const parts = step.parts.flatMap((part): TurnPart[] => {
		if (part.kind === "thought") return sent ? [part] : [];
		if (part.kind === "text") return part.text.length === 0 ? [] : [part];
		const key = callKey(step.id, part.index);
		return [
			{ kind: "call", index: part.index, wireId: part.wireId ?? key, name: part.tool, arguments: part.arguments },
			{
				kind: "result",
				index: part.index,
				output: elided.has(key) ? resultElided : part.result,
				isError: part.isError,
			},
		];
	});
	return { role: "step", producer: step.producer, parts };
}

export function readTurns(reads: readonly HistoryRead[]): Turn[] {
	return reads.map((read) => ({
		role: "step",
		parts: [
			{ kind: "call", index: 0, wireId: read.callId, name: read.tool, arguments: read.arguments },
			{ kind: "result", index: 0, output: read.text, isError: read.isError },
		],
	}));
}
