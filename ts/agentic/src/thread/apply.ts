// The one writer of a conversation record's core fields.

import { type Decoded, decode } from "@nyaaai/contract/shape";
import type {
	Entry,
	KnownEntry,
	MessageEntry,
	Slots,
	StepEntry,
	StoredCall,
	Thread,
	ThreadRun,
} from "@nyaaai/contract/shapes/thread";
import { type Replayed, type ReplaySkip, ThreadEvent, type ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import {
	entryId,
	foldDamaged,
	isKnown,
	redoable,
	rewindable,
	rewoundRuns,
	runOf,
	standingOf,
	titleFence,
} from "./entries";
import { endUndo, removed, swept, visibleThoughts } from "./prune";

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

/** Planned on a head that is gone, so it would never hold. */
const unplanned = (thread: Thread, after: string | undefined): boolean =>
	after !== undefined && !holdsId(thread, after);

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

/** One call of a stored step. */
function callAt(
	thread: Thread,
	at: { runId: string; stepId: string; index: number },
): { at: number; step: StepEntry; part: number; call: StoredCall } | ThreadRefusal {
	if (runOf(thread, at.runId) === undefined) return "unknownRun";
	const held = stepAt(thread, at.runId, at.stepId);
	if (held === undefined) return "unknownStep";
	const part = held.step.parts.findIndex((each) => each.kind === "call" && each.index === at.index);
	const call = held.step.parts[part];
	return call?.kind === "call" ? { ...held, part, call } : "unknownStep";
}

function withCall(thread: Thread, held: { at: number; step: StepEntry; part: number }, call: StoredCall): Thread {
	const parts = held.step.parts.map((each, at) => (at === held.part ? call : each));
	return replaced(thread, held.at, { ...held.step, parts });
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
			return wanted ? { ...entry, parts: visibleThoughts(entry.parts), thoughtsRetired: true } : entry;
		}),
	};
}

function prepared(thread: Thread, event: EventOf<"messagePrepared">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined) return "unknownMessage";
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
	if (held === undefined) return "unknownMessage";
	if (held.message.runId !== undefined) return "boundMessage";
	const run = openRun(thread, event.runId);
	if (typeof run === "string") return run;
	return replaced(thread, held.at, { ...held.message, runId: event.runId, startsRun: event.startsRun });
}

function taken(thread: Thread, event: EventOf<"messageTaken">): Applied {
	const held = messageAt(thread, event.message);
	if (held === undefined) return "unknownMessage";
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
	if (held === undefined) return "unknownMessage";
	const { message } = held;
	if (message.taken !== undefined) return "takenMessage";
	if (message.runId !== undefined && message.startsRun !== false) return "boundMessage";
	return removed(thread, (entry) => entry === message);
}

/** Ends undo, as a message does. */
function runStarted(thread: Thread, event: EventOf<"runStarted">): Applied {
	if (runOf(thread, event.id) !== undefined) return "knownRun";
	if (foldDamaged(thread)) return "damaged";
	const { kind: _kind, at, ...run } = event;
	const held = endUndo(thread);
	return { ...held, runs: [...held.runs, { ...run, startedAt: at }] };
}

/** Settles one call of a stored step, once; its run may have settled. */
function toolResult(thread: Thread, event: EventOf<"toolResult">): Applied {
	const held = callAt(thread, event);
	if (typeof held === "string") return held;
	const { call } = held;
	if (call.status !== undefined) return "settledCall";
	const { kind: _kind, runId: _runId, stepId: _stepId, index: _index, slots, ...outcome } = event;
	return withCall(thread, held, {
		...call,
		...outcome,
		...(slots === undefined ? {} : { slots: { ...call.slots, ...slots } }),
	});
}

/** The summary, its restored reads and the retired thoughts land together. One that holds deletes the reads of the summary it replaces. */
function summary(thread: Thread, event: EventOf<"summary">): Applied {
	const { kind, restored, retired: steps, ...rest } = event;
	if (unplanned(thread, event.after)) return "stale";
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
	const before = standingOf(thread).summary?.id;
	const next = retired(pushed(thread, { kind, ...rest }, ...reads), steps);
	if (before === undefined || standingOf(next).summary?.id !== event.id) return next;
	return removed(next, (entry) => isKnown(entry) && entry.kind === "restoredRead" && entry.summary === before);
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
	if (rewoundRuns(thread).has(event.through) || standingOf(thread).cut.has(event.through)) return "notCuttable";
	return holdsId(thread, event.id) ? "knownId" : pushed(thread, event);
}

/** Rows planned on the cut go with it. */
function uncut(thread: Thread, event: EventOf<"uncut">): Applied {
	const held = removed(thread, (entry) => isKnown(entry) && entry.kind === "cut" && entry.id === event.cut);
	return held === thread ? "unknownEntry" : swept(held);
}

/** A person's title always lands; a model's needs an untitled thread and its fence. */
function titled(thread: Thread, event: EventOf<"titled">): Applied {
	if (event.by === "model") {
		const now = titleFence(thread);
		const { fence } = event;
		if (thread.titledBy !== undefined || fence === undefined || now === null) return "stale";
		if (now.first !== fence.first) return "stale";
	}
	return { ...thread, title: event.title, titledBy: event.by };
}

function configured(thread: Thread, event: EventOf<"configured">): Thread {
	const { effort: _effort, ...rest } = thread;
	return { ...rest, model: event.model, ...(event.effort === undefined ? {} : { effort: event.effort }) };
}

/** A held id of the same owner and run replaces that entry's payload in place. */
function custom(thread: Thread, event: EventOf<"custom">): Applied {
	if (event.runId !== undefined && runOf(thread, event.runId) === undefined) return "unknownRun";
	const at = thread.entries.findIndex((entry) => entryId(entry) === event.id);
	const stored = thread.entries[at];
	if (stored === undefined) return pushed(thread, event);
	if (!isKnown(stored) || stored.kind !== "custom") return "knownId";
	if (stored.owner !== event.owner || stored.runId !== event.runId) return "knownId";
	return replaced(thread, at, { ...stored, payload: event.payload });
}

/** An absent value removes the name. A holder left with no name keeps no `slots`. */
function slotted<T extends { slots?: Slots }>(holder: T, name: string, value: unknown): T {
	const { slots: held, ...rest } = holder;
	const { [name]: _dropped, ...kept } = held ?? {};
	const next = value === undefined ? kept : { ...held, [name]: value };
	return (Object.keys(next).length === 0 ? rest : { ...rest, slots: next }) as T;
}

function slots(thread: Thread, event: EventOf<"slots">): Applied {
	const { on, name, value } = event;
	switch (on.kind) {
		case "thread":
			return slotted(thread, name, value);
		case "run":
			if (runOf(thread, on.id) === undefined) return "unknownRun";
			return withRun(thread, on.id, (run) => slotted(run, name, value));
		case "entry": {
			const at = thread.entries.findIndex((entry) => entryId(entry) === on.id);
			const held = thread.entries[at];
			if (held === undefined || !isKnown(held)) return "unknownEntry";
			if (held.kind !== "message" && held.kind !== "rewind") return "unknownEntry";
			return replaced(thread, at, slotted(held, name, value));
		}
		case "call": {
			const held = callAt(thread, on);
			return typeof held === "string" ? held : withCall(thread, held, slotted(held.call, name, value));
		}
	}
}

function landed(thread: Thread, event: ThreadEvent): Applied {
	switch (event.kind) {
		case "message":
			return holdsId(thread, event.id)
				? "knownId"
				: { ...pushed(endUndo(thread), event), lastActivity: event.at };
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
			return unplanned(thread, event.after) ? "stale" : runEntry(thread, event);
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
			return removed(thread, (entry) => isKnown(entry) && entry.kind === "rewind" && entry.id === event.rewind);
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
		case "slots":
			return slots(thread, event);
	}
}

/** The thread with the event applied, or why nothing changed. Only the event's own fields land. */
export function applyEvent(thread: Thread, event: ThreadEvent): Applied {
	const read = decode(ThreadEvent, event) as Decoded<ThreadEvent>;
	return read.ok ? landed(thread, read.value) : "malformed";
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

const unknownKind = (raw: unknown, path: readonly unknown[]): boolean =>
	path.length === 1 &&
	path[0] === "kind" &&
	typeof raw === "object" &&
	raw !== null &&
	typeof (raw as { kind?: unknown }).kind === "string";

/** Loads a log: each stored event in turn. One this build cannot read or apply is skipped and listed. */
export function replay(thread: Thread, events: readonly unknown[]): Replayed {
	const skipped: ReplaySkip[] = [];
	let held = thread;
	for (const [at, raw] of events.entries()) {
		const event = decode(ThreadEvent, raw) as Decoded<ThreadEvent>;
		if (!event.ok) {
			skipped.push({ at, why: unknownKind(raw, event.path) ? "unknownKind" : "malformed" });
			continue;
		}
		const next = landed(held, event.value);
		if (isRefusal(next)) skipped.push({ at, why: "refused", refusal: next });
		else held = next;
	}
	return { thread: held, skipped };
}
