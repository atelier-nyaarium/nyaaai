// What a conversation record sends to a model.

import { composeModelMessage, reminderBlocks } from "@nyaaai/contract/reminder";
import type {
	History,
	HistoryMessage,
	HistoryMessages,
	HistoryPart,
	HistoryRead,
	HistoryRun,
	HistoryStep,
} from "@nyaaai/contract/shapes/history";
import type { StoredReminder } from "@nyaaai/contract/shapes/reminder";
import type { Turn, TurnPart } from "@nyaaai/contract/shapes/step";
import type { KnownEntry, MessageEntry, StepEntry, Thread } from "@nyaaai/contract/shapes/thread";
import { resultElided, resultUnknown } from "../prompts";
import { callKey, knownEntries, rewoundRuns, ruled, standingOf, workingRun } from "./entries";

////////////////////////////////
//  Interfaces & Types

type Place = Pick<HistoryMessages, "after" | "last">;

////////////////////////////////
//  Functions & Helpers

const reachesModel = ruled("sent", true);

function byRun<T extends { runId: string }>(pairs: readonly T[], id: (pair: T) => string) {
	const held = new Map<string, Set<string>>();
	for (const pair of pairs) held.set(pair.runId, (held.get(pair.runId) ?? new Set<string>()).add(id(pair)));
	return (runId: string, entry: string): boolean => held.get(runId)?.has(entry) === true;
}

function composed(message: HistoryMessage, reminders: readonly StoredReminder[]): string {
	return composeModelMessage({
		...(message.files === undefined ? {} : { files: message.files }),
		reminders: reminderBlocks(reminders),
		body: message.text,
	});
}

export function messageText(message: HistoryMessage): string {
	return composed(message, message.reminders ?? []);
}

export const lastingOf = (message: HistoryMessage): StoredReminder[] =>
	(message.reminders ?? []).filter((reminder) => reminder.lifetime === "lasting");

/** Includes only lasting reminders. */
export function lastingText(message: HistoryMessage): string {
	return composed(message, lastingOf(message));
}

function historyMessage(entry: MessageEntry, reminders: readonly StoredReminder[]): HistoryMessage {
	const { id, engine, text, files } = entry;
	return {
		id,
		...(engine === undefined ? {} : { engine }),
		text,
		...(files === undefined || files.length === 0 ? {} : { files }),
		...(reminders.length === 0 ? {} : { reminders: [...reminders] }),
	};
}

interface PlacedStep {
	runId: string;
	id: string;
	at: number;
}

/** An untaken join maps to a later run's step. */
function answeredAt(
	entry: MessageEntry,
	at: number,
	own: readonly PlacedStep[],
	steps: readonly PlacedStep[],
): number | undefined {
	const after = entry.taken?.after;
	if (entry.startsRun === true || (entry.taken !== undefined && after === undefined)) return own[0]?.at;
	if (after === undefined) return steps.find((step) => step.runId !== entry.runId && step.at > at)?.at;
	const placed = own.findIndex((step) => step.id === after);
	return placed < 0 ? undefined : own[placed + 1]?.at;
}

/** Messages answered before the latest live `frontSent` lose passing reminders, and newer keyed reminders replace older ones. */
function shedReminders(
	entries: readonly KnownEntry[],
	rewound: ReadonlySet<string>,
	coldNow: boolean,
): (entry: MessageEntry) => readonly StoredReminder[] {
	const live = (runId: string | undefined) => runId !== undefined && !rewound.has(runId);
	const front = coldNow
		? entries.length
		: entries.findLastIndex((entry) => entry.kind === "frontSent" && live(entry.runId));
	if (front < 0) return (entry) => entry.reminders ?? [];
	const steps: PlacedStep[] = [];
	const own = new Map<string, PlacedStep[]>();
	for (const [at, entry] of entries.entries()) {
		if (entry.kind !== "step" || !live(entry.runId)) continue;
		const step = { runId: entry.runId, id: entry.id, at };
		steps.push(step);
		own.set(step.runId, [...(own.get(step.runId) ?? []), step]);
	}
	const sent = new Set<MessageEntry>();
	const newest = new Map<string, number>();
	for (const [at, entry] of entries.entries()) {
		if (entry.kind !== "message" || !live(entry.runId)) continue;
		const answered = answeredAt(entry, at, own.get(entry.runId ?? "") ?? [], steps);
		if (answered === undefined || answered >= front) continue;
		sent.add(entry);
		for (const { key } of entry.reminders ?? []) if (key !== undefined) newest.set(key, at);
	}
	const placeOfEntry = new Map(entries.map((entry, at) => [entry, at]));
	return (entry) =>
		(entry.reminders ?? []).filter(({ key, lifetime }) => {
			if (lifetime === "passing" && sent.has(entry)) return false;
			const replaced = key === undefined ? undefined : newest.get(key);
			return replaced === undefined || replaced <= (placeOfEntry.get(entry) ?? -1);
		});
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
				...(result === undefined ? { unsettled: true as const } : {}),
				...(part.effect === undefined ? {} : { effect: part.effect }),
			};
		}),
		...(entry.thoughtsRetired === true ? { thoughtsRetired: true as const } : {}),
	};
}

/** Rewound or covered entries stay out, untaken working-run joins wait, and `coldNow` sheds reminders as at a cold point. */
export function historyOf(thread: Thread, coldNow = false): History {
	const rewound = rewoundRuns(thread);
	const entries = knownEntries(thread);
	const standing = standingOf(thread);
	const { covers } = standing;
	const coveredRuns = new Set(covers.runs);
	const coveredStep = byRun(covers.steps, (step) => step.stepId);
	const coveredMessage = byRun(covers.messages, (message) => message.messageId);
	const hidden = (runId: string) => rewound.has(runId) || coveredRuns.has(runId);
	const working = workingRun(thread)?.id;
	const remindersOf = shedReminders(entries, rewound, coldNow);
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
		if (!reachesModel(entry)) continue;
		switch (entry.kind) {
			case "message": {
				const { runId } = entry;
				if (runId === undefined) continue;
				const place = placeOf(entry, working);
				if (place === null || hidden(runId) || coveredMessage(runId, entry.id)) continue;
				const { messages } = runOf(runId);
				const last = messages.at(-1);
				const said = historyMessage(entry, remindersOf(entry));
				if (last !== undefined && last.after === place.after && last.last === place.last)
					last.messages.push(said);
				else messages.push({ ...place, messages: [said] });
				break;
			}
			case "step":
				if (hidden(entry.runId) || coveredStep(entry.runId, entry.id)) continue;
				runOf(entry.runId).steps.push(historyStep(entry));
				break;
			case "restoredRead":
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
				break;
			case "summary":
				// Sent as the standing summary.
				break;
			default:
				entry satisfies never;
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
	text: part.messages.map(messageText).join("\n\n"),
});

/** A run in sent order. Messages follow the step that took them. One whose step is gone trails its run. */
export function runOrder(run: HistoryRun): (HistoryMessages | HistoryStep)[] {
	const steps = new Set(run.steps.map((step) => step.id));
	const leads = (part: HistoryMessages) => part.after === undefined && part.last !== true;
	const order: (HistoryMessages | HistoryStep)[] = run.messages.filter(leads);
	for (const step of run.steps) {
		order.push(step);
		for (const part of run.messages) if (part.after === step.id) order.push(part);
	}
	for (const part of run.messages)
		if (!leads(part) && (part.after === undefined || !steps.has(part.after))) order.push(part);
	return order;
}

function runTurns(run: HistoryRun, elided: ReadonlySet<string>): Turn[] {
	return runOrder(run).map((item) => ("parts" in item ? stepTurn(item, elided) : userTurn(item)));
}

/** A run a reader took from a CLI session is sent like any other: its calls as calls. */
export function turnsOf(runs: readonly HistoryRun[], elided: ReadonlySet<string>): Turn[] {
	return runs.flatMap((run) => runTurns(run, elided));
}

/** Each call with its result. `elided` names calls by `callKey`. */
export function stepTurn(step: HistoryStep, elided: ReadonlySet<string>): Turn {
	const parts = step.parts.flatMap((part): TurnPart[] => {
		if (part.kind === "thought") return step.thoughtsRetired === true ? [] : [part];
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
