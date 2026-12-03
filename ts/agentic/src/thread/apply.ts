// The one writer of a conversation record's core fields.

import type {
	Entry,
	KnownEntry,
	MessageEntry,
	StepEntry,
	StoredCall,
	Thread,
	ThreadRun,
} from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { entryId, foldDamaged, isKnown, redoable, rewindable, runOf, titleFence } from "./entries";

////////////////////////////////
//  Interfaces & Types

type EventOf<K extends ThreadEvent["kind"]> = Extract<ThreadEvent, { kind: K }>;

type Applied = Thread | ThreadRefusal;

////////////////////////////////
//  Functions & Helpers

const isRefusal = (applied: Applied): applied is ThreadRefusal => typeof applied === "string";

const holdsId = (thread: Thread, id: string): boolean => thread.entries.some((entry) => entryId(entry) === id);

const pushed = (thread: Thread, ...entries: KnownEntry[]): Thread => ({
	...thread,
	entries: [...thread.entries, ...entries],
});

function replaced(thread: Thread, at: number, entry: KnownEntry): Thread {
	const entries = [...thread.entries];
	entries[at] = entry;
	return { ...thread, entries };
}

function withRun(thread: Thread, id: string, update: (run: ThreadRun) => ThreadRun): Thread {
	return { ...thread, runs: thread.runs.map((run) => (run.id === id ? update(run) : run)) };
}

/** A run that still takes entries. */
function openRun(thread: Thread, id: string): ThreadRun | ThreadRefusal {
	const run = runOf(thread, id);
	if (run === undefined) return "unknownRun";
	return run.settledAt === undefined ? run : "settledRun";
}

/** A new entry of a run in flight. */
function runEntry(thread: Thread, entry: KnownEntry & { id: string; runId: string }): Applied {
	const run = openRun(thread, entry.runId);
	if (typeof run === "string") return run;
	return holdsId(thread, entry.id) ? "knownId" : pushed(thread, entry);
}

function messageAt(thread: Thread, id: string): { at: number; message: MessageEntry } | undefined {
	const at = thread.entries.findIndex((entry) => isKnown(entry) && entry.kind === "message" && entry.id === id);
	const message = thread.entries[at];
	return message !== undefined && isKnown(message) && message.kind === "message" ? { at, message } : undefined;
}

function stepAt(thread: Thread, runId: string, id: string): { at: number; step: StepEntry } | undefined {
	const at = thread.entries.findIndex(
		(entry) => isKnown(entry) && entry.kind === "step" && entry.id === id && entry.runId === runId,
	);
	const step = thread.entries[at];
	return step !== undefined && isKnown(step) && step.kind === "step" ? { at, step } : undefined;
}

function sameRuns(left: readonly string[], right: readonly string[]): boolean {
	const held = new Set(left);
	return held.size === new Set(right).size && right.every((run) => held.has(run));
}

function retired(thread: Thread, steps: readonly { runId: string; stepId: string }[]): Thread {
	if (steps.length === 0) return thread;
	return {
		...thread,
		entries: thread.entries.map((entry): Entry => {
			if (!isKnown(entry) || entry.kind !== "step" || entry.thoughtsRetired) return entry;
			const wanted = steps.some((step) => step.runId === entry.runId && step.stepId === entry.id);
			return wanted ? { ...entry, thoughtsRetired: true } : entry;
		}),
	};
}

function prepared(thread: Thread, event: EventOf<"messagePrepared">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined || held.message.withdrawn) return "unknownMessage";
	if (held.message.runId !== undefined) return "boundMessage";
	const { files: _files, note: _note, ...rest } = held.message;
	return replaced(thread, held.at, {
		...rest,
		...(event.files === undefined ? {} : { files: event.files }),
		...(event.note === undefined ? {} : { note: event.note }),
	});
}

function bound(thread: Thread, event: EventOf<"messageBound">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined || held.message.withdrawn) return "unknownMessage";
	if (held.message.runId !== undefined) return "boundMessage";
	const run = openRun(thread, event.runId);
	if (typeof run === "string") return run;
	return replaced(thread, held.at, { ...held.message, runId: event.runId, startsRun: event.startsRun });
}

function taken(thread: Thread, event: EventOf<"messageTaken">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined || held.message.withdrawn) return "unknownMessage";
	const { message } = held;
	if (message.runId === undefined || message.startsRun !== false) return "unknownMessage";
	if (message.taken !== undefined) return "takenMessage";
	if (event.after !== undefined && stepAt(thread, message.runId, event.after) === undefined) return "unknownStep";
	return replaced(thread, held.at, {
		...message,
		taken: event.after === undefined ? {} : { after: event.after },
	});
}

/** An unbound message, or a join its run has not taken. */
function withdrawn(thread: Thread, event: EventOf<"messageWithdrawn">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined || held.message.withdrawn) return "unknownMessage";
	const { message } = held;
	if (message.taken !== undefined) return "takenMessage";
	if (message.runId !== undefined && message.startsRun !== false) return "boundMessage";
	return replaced(thread, held.at, { ...message, withdrawn: true });
}

function runStarted(thread: Thread, event: EventOf<"runStarted">): Applied {
	if (runOf(thread, event.id) !== undefined) return "knownRun";
	if (foldDamaged(thread)) return "damaged";
	const { kind: _kind, at, ...run } = event;
	return { ...thread, runs: [...thread.runs, { ...run, startedAt: at }] };
}

/** Settles one call of a stored step, once; its run may have settled. */
function toolResult(thread: Thread, event: EventOf<"toolResult">): Applied {
	if (runOf(thread, event.runId) === undefined) return "unknownRun";
	const held = stepAt(thread, event.runId, event.stepId);
	if (held === undefined) return "unknownStep";
	const part = held.step.parts.findIndex((each) => each.kind === "call" && each.index === event.index);
	const call = held.step.parts[part];
	if (call?.kind !== "call") return "unknownStep";
	if (call.status !== undefined) return "settledCall";
	const { kind: _kind, runId: _runId, stepId: _stepId, index: _index, slots, ...outcome } = event;
	const settled: StoredCall = {
		...call,
		...outcome,
		...(slots === undefined ? {} : { slots: { ...call.slots, ...slots } }),
	};
	const parts = held.step.parts.map((each, at) => (at === part ? settled : each));
	return replaced(thread, held.at, { ...held.step, parts });
}

/** The summary, its restored reads and the retired thoughts land together. */
function summary(thread: Thread, event: EventOf<"summary">): Applied {
	const { kind, restored, retired: steps, ...rest } = event;
	if (event.runId !== undefined) {
		const run = openRun(thread, event.runId);
		if (typeof run === "string") return run;
	}
	const ids = [event.id, ...restored.map((read) => read.id)];
	if (new Set(ids).size !== ids.length || ids.some((id) => holdsId(thread, id))) return "knownId";
	const reads = restored.map(
		(read): KnownEntry => ({
			kind: "restoredRead",
			at: event.at,
			...(event.runId === undefined ? {} : { runId: event.runId }),
			summary: event.id,
			...read,
		}),
	);
	return retired(pushed(thread, { kind, ...rest }, ...reads), steps);
}

/** A title spend may follow its run's settling. */
function usage(thread: Thread, event: EventOf<"usage">): Applied {
	if (event.runId !== undefined) {
		const run = runOf(thread, event.runId);
		if (run === undefined) return "unknownRun";
		if (run.settledAt !== undefined && event.purpose !== "title") return "settledRun";
	}
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
}

/** A notice under a held id replaces that notice in place. */
function notice(thread: Thread, event: EventOf<"notice">): Applied {
	const run = openRun(thread, event.runId);
	if (typeof run === "string") return run;
	const at = thread.entries.findIndex((entry) => entryId(entry) === event.id);
	const stored = thread.entries[at];
	if (stored === undefined) return pushed(thread, event);
	if (!isKnown(stored) || stored.kind !== "notice" || stored.runId !== event.runId) return "knownId";
	return replaced(thread, at, { ...stored, notice: event.notice });
}

function rewind(thread: Thread, event: EventOf<"rewind">): Applied {
	const runs = rewindable(thread, event.entry);
	if (runs === null) return "notRewindable";
	if (!sameRuns(runs, event.runs)) return "stale";
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, { ...event, runs });
}

function cut(thread: Thread, event: EventOf<"cut">): Applied {
	const run = runOf(thread, event.through);
	if (run === undefined || run.settledAt === undefined) return "notCuttable";
	if ((event.mode === "compact") !== (event.summary !== undefined)) return "notCuttable";
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
}

function uncut(thread: Thread, event: EventOf<"uncut">): Applied {
	const known = thread.entries.filter(isKnown);
	if (!known.some((entry) => entry.kind === "cut" && entry.id === event.cut)) return "unknownEntry";
	if (known.some((entry) => entry.kind === "uncut" && entry.cut === event.cut)) return "unknownEntry";
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
}

/** A person's title always lands; a model's needs an untitled thread and its fence. */
function titled(thread: Thread, event: EventOf<"titled">): Applied {
	if (event.by === "model") {
		const now = titleFence(thread);
		const { fence } = event;
		if (thread.titledBy !== undefined || fence === undefined || now === null) return "stale";
		if (now.first !== fence.first || now.moves !== fence.moves) return "stale";
	}
	return { ...thread, title: event.title, titledBy: event.by };
}

function configured(thread: Thread, event: EventOf<"configured">): Thread {
	const { effort: _effort, ...rest } = thread;
	return { ...rest, model: event.model, ...(event.effort === undefined ? {} : { effort: event.effort }) };
}

function custom(thread: Thread, event: EventOf<"custom">): Applied {
	if (event.runId !== undefined && runOf(thread, event.runId) === undefined) return "unknownRun";
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
}

/** The thread with the event applied, or why nothing changed. */
export function applyEvent(thread: Thread, event: ThreadEvent): Applied {
	switch (event.kind) {
		case "message":
			return holdsId(thread, event.id) ? "knownId" : { ...pushed(thread, event), lastActivity: event.at };
		case "messagePrepared":
			return prepared(thread, event);
		case "messageBound":
			return bound(thread, event);
		case "messageTaken":
			return taken(thread, event);
		case "messageWithdrawn":
			return withdrawn(thread, event);
		case "runStarted":
			return runStarted(thread, event);
		case "runLive":
		case "stopRequested":
		case "runSettled": {
			const run = openRun(thread, event.runId);
			if (typeof run === "string") return run;
			if (event.kind === "runLive") return withRun(thread, run.id, (held) => ({ ...held, liveAt: event.at }));
			if (event.kind === "runSettled")
				return withRun(thread, run.id, (held) => ({ ...held, settledAt: event.at, end: event.end }));
			return withRun(thread, run.id, (held) => ({ stopRequestedAt: event.at, ...held }));
		}
		case "stepEnded": {
			const { kind: _kind, ...step } = event;
			return runEntry(thread, { kind: "step", ...step });
		}
		case "toolResult":
			return toolResult(thread, event);
		case "summary":
			return summary(thread, event);
		case "rotation":
		case "skipped":
		case "turnEnd":
			return runEntry(thread, event);
		case "thoughtsRetired":
			return retired(thread, event.steps);
		case "usage":
			return usage(thread, event);
		case "notice":
			return notice(thread, event);
		case "rewind":
			return rewind(thread, event);
		case "redo":
			if (redoable(thread) !== event.rewind) return "notRedoable";
			return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
		case "cut":
			return cut(thread, event);
		case "uncut":
			return uncut(thread, event);
		case "titled":
			return titled(thread, event);
		case "configured":
			return configured(thread, event);
		case "custom":
			return custom(thread, event);
	}
}

/** Every event, stopping at the first refusal. */
export function applyEvents(thread: Thread, events: readonly ThreadEvent[]): Applied {
	let held = thread;
	for (const event of events) {
		const next = applyEvent(held, event);
		if (isRefusal(next)) return next;
		held = next;
	}
	return held;
}
