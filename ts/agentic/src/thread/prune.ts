// Deleting what can no longer come back.

import type {
	Coverage,
	Entry,
	KnownEntry,
	Spend,
	StepPart,
	StepTokens,
	SummaryEntry,
	Thread,
} from "@nyaaai/contract/shapes/thread";
import type { Cost } from "@nyaaai/contract/shapes/usage";
import { callKey, entryId, entryRun, isKnown, knownEntries, rewoundRuns, standingOf, stepCalls } from "./entries";

////////////////////////////////
//  Functions & Helpers

function addTokens(left: StepTokens | undefined, right: StepTokens | undefined): StepTokens | undefined {
	if (left === undefined || right === undefined) return left ?? right;
	const cached =
		left.cached === undefined && right.cached === undefined
			? {}
			: { cached: (left.cached ?? 0) + (right.cached ?? 0) };
	return { input: left.input + right.input, output: left.output + right.output, ...cached };
}

/** An unpriced side adds nothing. */
function addCost(left: Cost | undefined, right: Cost | undefined): Cost | undefined {
	if (left === undefined || right === undefined) return left ?? right;
	if (left.unpriced === true) return right;
	if (right.unpriced === true) return left;
	return { usd: left.usd + right.usd, estimated: left.estimated || right.estimated };
}

/** What a row cost. */
function spendOf(entry: Entry): Spend | undefined {
	if (!isKnown(entry)) return undefined;
	return entry.kind === "step" || entry.kind === "usage" || entry.kind === "summary" ? entry : undefined;
}

/** Both spends together. */
export function added(total: Spend | undefined, spend: Spend | undefined): Spend | undefined {
	const tokens = addTokens(total?.tokens, spend?.tokens);
	const cost = addCost(total?.cost, spend?.cost);
	if (tokens === undefined && cost === undefined) return undefined;
	return { ...(tokens === undefined ? {} : { tokens }), ...(cost === undefined ? {} : { cost }) };
}

/** The thread without the rows `gone` names; their spend joins `pruned`. */
export function removed(thread: Thread, gone: (entry: Entry) => boolean): Thread {
	let pruned = thread.pruned;
	const entries = thread.entries.filter((entry) => {
		if (!gone(entry)) return true;
		pruned = added(pruned, spendOf(entry));
		return false;
	});
	if (entries.length === thread.entries.length) return thread;
	return { ...thread, entries, ...(pruned === undefined ? {} : { pruned }) };
}

export const isCompaction = (entry: Entry): entry is Extract<KnownEntry, { kind: "summary" | "rotation" }> =>
	isKnown(entry) && (entry.kind === "summary" || entry.kind === "rotation");

/** A summary or rotation planned on a row that is gone never holds again; nor do a gone summary's reads. */
export function swept(thread: Thread): Thread {
	let held = thread;
	for (;;) {
		const ids = new Set(held.entries.map(entryId));
		const next = removed(held, (entry) => {
			if (isCompaction(entry)) return entry.after !== undefined && !ids.has(entry.after);
			return isKnown(entry) && entry.kind === "restoredRead" && !ids.has(entry.summary);
		});
		if (next === held) return held;
		held = next;
	}
}

/** Runs and their rows. A summary or rotation made in one, covering only live runs, stays without its run. */
export function withoutRuns(thread: Thread, dead: ReadonlySet<string>): Thread {
	if (dead.size === 0) return thread;
	const live = (covers: Coverage) => !covers.affectedRuns.some((run) => dead.has(run));
	const held = removed(thread, (entry) => {
		if (isCompaction(entry)) return !live(entry.covers);
		if (isKnown(entry) && entry.kind === "rewind") return entry.runs.some((run) => dead.has(run));
		const run = entryRun(entry);
		return run !== undefined && dead.has(run);
	});
	const entries = held.entries.map((entry): Entry => {
		if (!isCompaction(entry) || entry.runId === undefined || !dead.has(entry.runId)) return entry;
		const { runId: _runId, ...rest } = entry;
		return rest;
	});
	return { ...held, entries, runs: held.runs.filter((run) => !dead.has(run.id)) };
}

/** Undo ends: rewound runs go with their rows, and a replaced summary's reads. */
export function endUndo(thread: Thread): Thread {
	const held = withoutRuns(thread, rewoundRuns(thread));
	const standing = standingOf(held).summary?.id;
	return swept(
		removed(held, (entry) => isKnown(entry) && entry.kind === "restoredRead" && entry.summary !== standing),
	);
}

/** Deletes the runs a summary covers and every compaction before it. The summary then leads the thread. */
export function withoutCovered(thread: Thread, summary: SummaryEntry): Thread {
	const dead = new Set(summary.covers.runs);
	const at = thread.entries.indexOf(summary);
	const before = new Set(thread.entries.slice(0, at).filter(isCompaction).map(entryId));
	const held = removed(thread, (entry) => {
		if (isCompaction(entry)) return before.has(entry.id);
		return isKnown(entry) && entry.kind === "restoredRead" && before.has(entry.summary);
	});
	const uncovered = ({ runs, steps, messages, affectedRuns, elided }: Coverage): Coverage => ({
		runs: runs.filter((run) => !dead.has(run)),
		steps: steps.filter(({ runId }) => !dead.has(runId)),
		messages: messages.filter(({ runId }) => !dead.has(runId)),
		affectedRuns: affectedRuns.filter((run) => !dead.has(run)),
		elided: elided.filter((key) => !gone.has(key)),
	});
	const gone = new Set(
		knownEntries(thread).flatMap((entry) =>
			entry.kind === "step" && dead.has(entry.runId)
				? stepCalls(entry).map((call) => callKey(entry.id, call.index))
				: [],
		),
	);
	const entries = held.entries.map((entry) =>
		isCompaction(entry) ? { ...entry, covers: uncovered(entry.covers) } : entry,
	);
	const kept = withoutRuns({ ...held, entries }, dead);
	const { after: _after, ...lead } = { ...summary, covers: uncovered(summary.covers) };
	return { ...kept, entries: [lead, ...kept.entries.filter((entry) => entryId(entry) !== summary.id)] };
}

/** Thoughts that never go back keep only their visible text. */
export function visibleThoughts(parts: readonly StepPart[]): StepPart[] {
	return parts.flatMap((part): StepPart[] => {
		if (part.kind !== "thought") return [part];
		const { segments } = part;
		return segments === undefined || segments.length === 0 ? [] : [{ kind: "thought", type: part.type, segments }];
	});
}
