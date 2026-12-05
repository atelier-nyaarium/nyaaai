// Reading a conversation record's entries.

import {
	type Coverage,
	DAMAGED,
	type DamagedEntry,
	type Entry,
	KNOWN_KINDS,
	type KnownEntry,
	type MessageEntry,
	type StepEntry,
	type StoredCall,
	type SummaryEntry,
	type Thread,
	type ThreadRun,
} from "@nyaaai/contract/shapes/thread";
import type { TitleFence } from "@nyaaai/contract/shapes/threadEvent";
import { type EntryOf, KIND_RULES, type Kind, type KindRules, type KindsWhere, RAW_RULES } from "./kindRules";

////////////////////////////////
//  Interfaces & Types

/** The compaction state that holds. */
export interface Standing {
	/** The entry that last set it. */
	head?: string;
	summary?: { id: string; text: string };
	covers: Coverage;
}

////////////////////////////////
//  Constants

export const NO_COVER: Coverage = { runs: [], steps: [], messages: [], affectedRuns: [], elided: [] };

////////////////////////////////
//  Functions & Helpers

/** Holds for every entry of a decoded record. */
export const isKnown = (entry: Entry): entry is KnownEntry =>
	typeof entry.kind === "string" && KNOWN_KINDS.has(entry.kind);

/** A record with nothing in it. */
export function emptyThread(of: { id: string; at: number; model?: string; effort?: string }): Thread {
	const { at, ...named } = of;
	return { version: 2, title: "", createdAt: at, lastActivity: at, ...named, runs: [], entries: [] };
}

export function knownEntries(thread: Thread): KnownEntry[] {
	return thread.entries.filter(isKnown);
}

const isKind = (kind: string): kind is Kind => KNOWN_KINDS.has(kind);

/** Raw and damaged entries answer `RAW_RULES`. */
export const rulesOf = (entry: Entry): KindRules => (isKnown(entry) ? KIND_RULES[entry.kind] : RAW_RULES);

/** What a stored kind answers; one this build does not know answers `RAW_RULES`. */
export const storedRules = (kind: string | undefined): KindRules =>
	kind !== undefined && isKind(kind) ? KIND_RULES[kind] : RAW_RULES;

/** Holds for a known entry whose `column` holds `value`. */
export function ruled<C extends keyof KindRules, V extends KindRules[C]>(column: C, value: V) {
	return (entry: Entry): entry is EntryOf<KindsWhere<C, V>> =>
		isKnown(entry) && KIND_RULES[entry.kind][column] === value;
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

/** A damaged or unknown entry answers the run it was stored with. */
export function entryRun(entry: Entry): string | undefined {
	if (!isKnown(entry)) return textAt(entry, "runId");
	if (entry.kind === DAMAGED) return textAt(entry.value, "runId");
	return "runId" in entry ? entry.runId : undefined;
}

export const runOf = (thread: Thread, id: string): ThreadRun | undefined => thread.runs.find((run) => run.id === id);

export const callKey = (stepId: string, index: number): string => `${stepId}/${index}`;

export const stepCalls = (step: Pick<StepEntry, "parts">): StoredCall[] =>
	step.parts.filter((part): part is StoredCall => part.kind === "call");

/** Runs of every rewind that stands. */
export function rewoundRuns(thread: Thread): Set<string> {
	const rewound = new Set<string>();
	for (const entry of knownEntries(thread))
		if (entry.kind === "rewind") for (const run of entry.runs) rewound.add(run);
	return rewound;
}

/** The last run, while unsettled. */
export function workingRun(thread: Thread): ThreadRun | undefined {
	const run = thread.runs.at(-1);
	return run !== undefined && run.settledAt === undefined ? run : undefined;
}

export function standingOf(thread: Thread): Standing {
	const rewound = rewoundRuns(thread);
	let head: string | undefined;
	let summary: Standing["summary"];
	let covers = NO_COVER;
	for (const entry of knownEntries(thread)) {
		if (entry.kind !== "summary" && entry.kind !== "rotation") continue;
		if (entry.after !== undefined && entry.after !== head) continue;
		if (entry.covers.affectedRuns.some((run) => rewound.has(run))) continue;
		head = entry.id;
		covers = entry.covers;
		if (entry.kind === "summary") summary = { id: entry.id, text: entry.text };
	}
	return { ...(head === undefined ? {} : { head }), ...(summary === undefined ? {} : { summary }), covers };
}

export const startsShownRun = (entry: KnownEntry, hidden: ReadonlySet<string>): entry is MessageEntry =>
	entry.kind === "message" && entry.startsRun === true && entry.runId !== undefined && !hidden.has(entry.runId);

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

/** The latest rewind. */
export function redoable(thread: Thread): string | null {
	return knownEntries(thread).findLast((entry) => entry.kind === "rewind")?.id ?? null;
}

/** Runs a compaction above this row covers: through the last shown, settled run before the row's own. Null when a summary covers them already. */
export function runsAbove(thread: Thread, row: string): string[] | null {
	const entries = placedEntries(thread);
	const at = entries.findIndex((entry) => entryId(entry) === row);
	const pressed = entries[at];
	if (pressed === undefined) return null;
	const own = entryRun(pressed);
	const working = workingRun(thread)?.id;
	const rewound = rewoundRuns(thread);
	const above = new Set(entries.slice(0, at).map(entryRun));
	const reach = thread.runs.findLastIndex(
		({ id }) => above.has(id) && id !== own && id !== working && !rewound.has(id),
	);
	const through = thread.runs[reach];
	if (through === undefined || standingOf(thread).covers.runs.includes(through.id)) return null;
	return thread.runs
		.slice(0, reach + 1)
		.map((run) => run.id)
		.filter((run) => !rewound.has(run));
}

/** The summary made between runs since the last message, or null. */
export function uncompactable(thread: Thread): string | null {
	const last = knownEntries(thread).findLast(
		({ kind }) => kind === "message" || kind === "summary" || kind === "rotation",
	);
	if (last?.kind !== "summary" || last.runId !== undefined || last.covers.runs.length === 0) return null;
	return last.id;
}

/** The summary, when it covers runs to delete. */
export function clearable(thread: Thread, summary: string): SummaryEntry | null {
	const held = knownEntries(thread).find((entry) => entry.kind === "summary" && entry.id === summary);
	if (held?.kind !== "summary" || held.covers.runs.length === 0) return null;
	const rewound = rewoundRuns(thread);
	return held.covers.affectedRuns.some((run) => rewound.has(run)) ? null : held;
}

/** What a model's title must still find when it lands. */
export function titleFence(thread: Thread): TitleFence | null {
	const rewound = rewoundRuns(thread);
	const first = knownEntries(thread).find((entry) => startsShownRun(entry, rewound));
	return first === undefined ? null : { first: first.id };
}

export function damagedEntries(thread: Thread): DamagedEntry[] {
	return knownEntries(thread).filter((entry): entry is DamagedEntry => entry.kind === DAMAGED);
}

/** A damaged entry whose kind blocks a new run. */
export function foldDamaged(thread: Thread): boolean {
	return damagedEntries(thread).some(({ value }) => storedRules(textAt(value, "kind")).blocksRun);
}

/** Sent order: a taken message sits right after the step that came before it. */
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

const placedByCode = ruled("shown", "special");

/** Display order: as sent, and each summary below the last run it covers whole. Rewound runs and the summaries they void are left out. */
export function shownEntries(thread: Thread): Entry[] {
	const rewound = rewoundRuns(thread);
	const below = new Map<string, Entry[]>();
	const rest = placedEntries(thread).filter((entry) => {
		const run = entryRun(entry);
		if (run !== undefined && rewound.has(run)) return false;
		if (rulesOf(entry).shown === "hidden") return false;
		if (!placedByCode(entry)) return true;
		const { runs, affectedRuns } = entry.covers;
		if (affectedRuns.some((run) => rewound.has(run))) return false;
		const last = thread.runs.findLast((run) => runs.includes(run.id));
		if (last === undefined) return true;
		below.set(last.id, [...(below.get(last.id) ?? []), entry]);
		return false;
	});
	const ends = new Map<string | undefined, Entry>();
	for (const entry of rest) if (!rulesOf(entry).trails) ends.set(entryRun(entry), entry);
	return rest.flatMap((entry) => {
		const run = entryRun(entry);
		return run !== undefined && ends.get(run) === entry ? [entry, ...(below.get(run) ?? [])] : [entry];
	});
}
