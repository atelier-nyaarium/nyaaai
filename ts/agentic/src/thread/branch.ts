// A new conversation from part of another.

import type { Entry, Thread } from "@nyaaai/contract/shapes/thread";
import { entryId, entryRun, isKnown, placedEntries, rewoundRuns, ruled, rulesOf, workingRun } from "./entries";
import { endUndo, withoutRuns } from "./prune";

////////////////////////////////
//  Functions & Helpers

const keptByCode = ruled("branch", "special");

/** Spend stays with the thread that paid it. */
function unpaid(entry: Entry): Entry {
	if (!isKnown(entry) || entry.kind !== "summary" || entry.runId !== undefined) return entry;
	const { tokens: _tokens, cost: _cost, ...rest } = entry;
	return rest;
}

/**
 * The rows shown at or above `through`, as a thread of their own. Null when no row has that id.
 * Rewound runs and the working run stay behind. So does a summary made between runs that covers the row's own.
 */
export function branchOf(source: Thread, through: string, init: { id: string; now: number }): Thread | null {
	const placed = placedEntries(source);
	const at = placed.findIndex((entry) => entryId(entry) === through);
	if (at < 0) return null;
	const above = new Set(placed.slice(0, at + 1));
	const working = workingRun(source)?.id;
	const dead = new Set([...rewoundRuns(source), ...(working === undefined ? [] : [working])]);
	const runAt = (id: string | undefined) => source.runs.findIndex((run) => run.id === id);
	let reach = -1;
	for (const entry of above) {
		const run = entryRun(entry);
		if (run !== undefined && !dead.has(run)) reach = Math.max(reach, runAt(run));
	}
	const summaries = new Set<string>();
	const entries = source.entries.filter((entry) => {
		const { branch } = rulesOf(entry);
		if (branch === "drop") return false;
		if (keptByCode(entry))
			switch (entry.kind) {
				case "restoredRead":
					return summaries.has(entry.summary);
				case "summary": {
					const between = entry.runId === undefined && entry.covers.runs.length > 0;
					if (between && entry.id !== through && entry.covers.affectedRuns.some((run) => runAt(run) >= reach))
						return false;
					if (!between && !above.has(entry)) return false;
					summaries.add(entry.id);
					return true;
				}
				case "usage":
					return above.has(entry) && entry.runId !== undefined && entry.purpose !== "title";
				default:
					return entry satisfies never;
			}
		if (!above.has(entry)) return false;
		return branch === "keep" || entryRun(entry) !== undefined;
	});
	const { pruned: _pruned, convertedFrom: _convertedFrom, branchedFrom, ...rest } = source;
	const held = endUndo(withoutRuns({ ...rest, entries }, dead));
	const kept = new Set(held.entries.map(entryRun));
	const { pruned: _spent, ...copy } = held;
	return {
		...copy,
		id: init.id,
		createdAt: init.now,
		lastActivity: init.now,
		branchedFrom: { thread: source.id, entry: through, root: branchedFrom?.root ?? source.id },
		runs: held.runs.filter((run) => kept.has(run.id)).map((run) => ({ ...run, from: run.from ?? source.id })),
		entries: held.entries.map(unpaid),
	};
}
