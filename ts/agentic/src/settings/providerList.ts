// Changes to the stored provider list, each from one list to the next.

import type { EntryFields, ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { parseEntry } from "../provider/entry";

////////////////////////////////
//  Interfaces & Types

/** Why an edit saved nothing. */
export type Refusal = "invalid" | "rejected" | "unreachable" | "insecure" | "changed" | "missing";

/** The next list, or why there is none. */
export type Planned = readonly ProviderEntry[] | Refusal;

/** `kind` and `plan` are what the entry must still have. */
export type EntryPatch = Partial<Pick<EntryFields, "kind" | "plan" | "label" | "url">>;

////////////////////////////////
//  Functions & Helpers

function replaced(stored: readonly ProviderEntry[], id: string, patch: Partial<EntryFields>): Planned {
	const held = stored.find((entry) => entry.id === id);
	if (held === undefined) return "missing";
	const next = parseEntry({ ...held, ...patch });
	return next === undefined ? "invalid" : stored.map((entry) => (entry.id === id ? next : entry));
}

/** A listed id is refused. */
export function addEntry(stored: readonly ProviderEntry[], entry: ProviderEntry): Planned {
	const next = parseEntry(entry);
	return next === undefined || stored.some(({ id }) => id === next.id) ? "invalid" : [...stored, next];
}

export function editEntry(stored: readonly ProviderEntry[], id: string, patch: EntryPatch): Planned {
	const held = stored.find((entry) => entry.id === id);
	if (held !== undefined) {
		if (patch.kind !== undefined && patch.kind !== held.kind) return "changed";
		if (patch.plan !== undefined && patch.plan !== held.plan) return "changed";
	}
	return replaced(stored, id, patch);
}

/** A plan without it keeps none. */
export function setExtraUsage(stored: readonly ProviderEntry[], id: string, on: boolean): Planned {
	return replaced(stored, id, { extraUsage: on });
}

export function removeEntry(stored: readonly ProviderEntry[], id: string): readonly ProviderEntry[] {
	return stored.filter((entry) => entry.id !== id);
}

/** Named entries first, in that order; the rest keep theirs. */
export function reorderEntries(stored: readonly ProviderEntry[], ids: readonly string[]): readonly ProviderEntry[] {
	const rank = (entry: ProviderEntry): number => {
		const at = ids.indexOf(entry.id);
		return at < 0 ? ids.length : at;
	};
	return [...stored].sort((left, right) => rank(left) - rank(right));
}
