// Reading a conversation record's entries.

import {
	DAMAGED,
	type DamagedEntry,
	type Entry,
	KNOWN_KINDS,
	type KnownEntry,
	type MessageEntry,
	type StepEntry,
	type StoredCall,
	type Thread,
	type ThreadRun,
} from "@nyaaai/contract/shapes/thread";
import type { TitleFence } from "@nyaaai/contract/shapes/threadEvent";

////////////////////////////////
//  Constants

/** Kinds the fold reads; a damaged one makes it unsafe. */
const FOLD_KINDS: ReadonlySet<string> = new Set([
	"message",
	"step",
	"summary",
	"rotation",
	"restoredRead",
	"rewind",
	"redo",
	"cut",
	"uncut",
]);

////////////////////////////////
//  Functions & Helpers

/** Holds for every entry of a decoded record. */
export const isKnown = (entry: Entry): entry is KnownEntry =>
	typeof entry.kind === "string" && KNOWN_KINDS.has(entry.kind);

export function knownEntries(thread: Thread): KnownEntry[] {
	return thread.entries.filter(isKnown);
}

const textAt = (held: Record<string, unknown>, key: string): string | undefined => {
	const value = held[key];
	return typeof value === "string" ? value : undefined;
};

/** A damaged entry answers the id it was stored with. */
export function entryId(entry: Entry): string | undefined {
	if (!isKnown(entry)) return textAt(entry, "id");
	return entry.kind === DAMAGED ? textAt(entry.value, "id") : entry.id;
}

export const runOf = (thread: Thread, id: string): ThreadRun | undefined => thread.runs.find((run) => run.id === id);

export const callKey = (stepId: string, index: number): string => `${stepId}/${index}`;

export const stepCalls = (step: Pick<StepEntry, "parts">): StoredCall[] =>
	step.parts.filter((part): part is StoredCall => part.kind === "call");

/** Rewinds and redos in list order. */
export function rewoundRuns(thread: Thread): Set<string> {
	const rewound = new Set<string>();
	const byRewind = new Map<string, readonly string[]>();
	for (const entry of knownEntries(thread)) {
		if (entry.kind === "rewind") {
			byRewind.set(entry.id, entry.runs);
			for (const run of entry.runs) rewound.add(run);
		}
		if (entry.kind === "redo") for (const run of byRewind.get(entry.rewind) ?? []) rewound.delete(run);
	}
	return rewound;
}

/** The last run, while unsettled. */
export function workingRun(thread: Thread): ThreadRun | undefined {
	const run = thread.runs.at(-1);
	return run !== undefined && run.settledAt === undefined ? run : undefined;
}

export const startsShownRun = (entry: KnownEntry, rewound: ReadonlySet<string>): entry is MessageEntry =>
	entry.kind === "message" &&
	entry.startsRun === true &&
	entry.runId !== undefined &&
	entry.withdrawn !== true &&
	!rewound.has(entry.runId);

/** Shown runs from this message on, or null when it starts none. */
export function rewindable(thread: Thread, message: string): string[] | null {
	const rewound = rewoundRuns(thread);
	const from = knownEntries(thread).find((entry) => entry.kind !== DAMAGED && entry.id === message);
	if (from === undefined || !startsShownRun(from, rewound)) return null;
	const at = thread.runs.findIndex((run) => run.id === from.runId);
	if (at < 0) return null;
	return thread.runs
		.slice(at)
		.map((run) => run.id)
		.filter((run) => !rewound.has(run));
}

/** The latest rewind, until a message or a redo follows it. */
export function redoable(thread: Thread): string | null {
	for (let at = thread.entries.length - 1; at >= 0; at--) {
		const entry = thread.entries[at];
		if (entry === undefined || !isKnown(entry)) continue;
		if (entry.kind === "message" || entry.kind === "redo") return null;
		if (entry.kind === "rewind") return entry.id;
	}
	return null;
}

/** What a model's title must still find when it lands. */
export function titleFence(thread: Thread): TitleFence | null {
	const rewound = rewoundRuns(thread);
	const entries = knownEntries(thread);
	const first = entries.find((entry) => startsShownRun(entry, rewound));
	if (first === undefined) return null;
	const moves = entries.filter((entry) => entry.kind === "rewind" || entry.kind === "redo").length;
	return { first: first.id, moves };
}

export function damagedEntries(thread: Thread): DamagedEntry[] {
	return knownEntries(thread).filter((entry): entry is DamagedEntry => entry.kind === DAMAGED);
}

/** A damaged entry the fold would have read. */
export function foldDamaged(thread: Thread): boolean {
	return damagedEntries(thread).some(({ value }) => FOLD_KINDS.has(textAt(value, "kind") ?? ""));
}

/** Display order: a taken message sits right after the step that came before it. */
export function placedEntries(thread: Thread): Entry[] {
	const moved = new Map<string, MessageEntry[]>();
	for (const entry of knownEntries(thread)) {
		if (entry.kind !== "message" || entry.taken?.after === undefined) continue;
		moved.set(entry.taken.after, [...(moved.get(entry.taken.after) ?? []), entry]);
	}
	if (moved.size === 0) return thread.entries;
	const stepAt = new Map<string, number>();
	for (const [at, entry] of thread.entries.entries())
		if (isKnown(entry) && entry.kind === "step" && moved.has(entry.id)) stepAt.set(entry.id, at);
	const later = (entry: Entry): entry is MessageEntry =>
		isKnown(entry) &&
		entry.kind === "message" &&
		entry.taken?.after !== undefined &&
		(stepAt.get(entry.taken.after) ?? -1) > thread.entries.indexOf(entry);
	const placed: Entry[] = [];
	for (const entry of thread.entries) {
		if (later(entry)) continue;
		placed.push(entry);
		if (isKnown(entry) && entry.kind === "step") placed.push(...(moved.get(entry.id) ?? []).filter(later));
	}
	return placed;
}
