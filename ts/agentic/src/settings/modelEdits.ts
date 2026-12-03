// Model edits: what is stored in, what changes out.

import type { StoredRegistry, TestRecord } from "@nyaaai/contract/shapes/model";
import type { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import type { RefusalCode } from "@nyaaai/contract/shapes/settings";
import type { Effort } from "@nyaaai/contract/shapes/step";
import { EFFORTS } from "../effort";
import {
	curatedUnder,
	offered,
	parseTestRecord,
	passed,
	registryFor,
	registryOf,
	registryRows,
	select,
	testedUnder,
} from "../models/registry";
import { parseRowKey } from "../models/rowKey";
import type { Served } from "../provider/resolver";
import type { StoredPick } from "./models";

////////////////////////////////
//  Interfaces & Types

/** Each field is the whole new value; none: nothing to write. */
export interface ModelChange {
	pick?: { use: string; key: string };
	effort?: { use: string; effort: Effort };
	/** Keys by entry. */
	added?: StoredRegistry["added"];
	/** Families and keys. */
	hidden?: StoredRegistry["hidden"];
	zdrOnly?: boolean;
}

/** A record for its entry and key, and the added models if it passed. */
export interface RecordPlan extends Pick<ModelChange, "added"> {
	record: TestRecord;
}

type Entries = readonly Pick<ProviderEntry, "id" | "kind">[];

////////////////////////////////
//  Functions & Helpers

/** Keeps the effort: a pick resolves it. */
export function editPick(
	stored: StoredPick,
	use: string,
	list: readonly Served[],
	key: string,
): ModelChange | RefusalCode {
	if (!list.some((option) => option.key === key)) return "notOffered";
	return stored.key === key ? {} : { pick: { use, key } };
}

/** Judged by the stored pick over the list. */
export function editEffort(
	stored: StoredPick,
	use: string,
	list: readonly Served[],
	typed: string,
): ModelChange | RefusalCode {
	const views = list.map((option) => option.view);
	const picked = select(stored.key, views).id;
	const efforts = list.find((option) => option.key === picked)?.view.efforts ?? [];
	const effort = EFFORTS.find((each) => each === typed && efforts.includes(each));
	if (effort === undefined) return "noEffort";
	return stored.effort === effort ? {} : { effort: { use, effort } };
}

/** Hides or shows the row's family; an added model is its own. */
export function editShown(
	stored: StoredRegistry,
	entries: Entries,
	key: string,
	shown: boolean,
): ModelChange | RefusalCode {
	const row = registryRows(stored, entries).find((each) => each.key === key);
	if (row === undefined || !offered(row, registryOf(stored, entries))) return "notInTable";
	const { family } = row;
	if (stored.hidden.includes(family) !== shown) return {};
	return { hidden: shown ? stored.hidden.filter((each) => each !== family) : [...stored.hidden, family] };
}

/** Adds a passed model again, with no test. */
export function addModel(
	stored: StoredRegistry,
	entries: Entries,
	entry: string,
	key: string,
): ModelChange | RefusalCode {
	if (!entries.some(({ id }) => id === entry)) return "notPassed";
	const { tested, added } = registryFor(stored, entry);
	const record = tested.get(key);
	if (record === undefined || !passed(record)) return "notPassed";
	return added.includes(key) ? {} : { added: withAdded(stored, entry, [...added, key]) };
}

/** A key no entry adds is hidden no more. */
export function removeModel(
	stored: StoredRegistry,
	entries: Entries,
	entry: string,
	key: string,
): ModelChange | RefusalCode {
	const keys = entries.some(({ id }) => id === entry) ? registryFor(stored, entry).added : [];
	if (!keys.includes(key)) return "notAdded";
	const left = keys.filter((each) => each !== key);
	const added = withAdded(stored, entry, left);
	const elsewhere = Object.values(added).some((each) => each.includes(key));
	if (elsewhere || !stored.hidden.includes(key)) return { added };
	return { added, hidden: stored.hidden.filter((each) => each !== key) };
}

export function editZdrOnly(stored: boolean, on: boolean): ModelChange {
	return stored === on ? {} : { zdrOnly: on };
}

/** What a host's `ModelRegistry.record` writes, beside the records it cannot read. */
export function planRecord(
	stored: StoredRegistry,
	entries: Entries,
	entry: string,
	key: string,
	record: TestRecord,
): RecordPlan | RefusalCode {
	const listed = entries.find(({ id }) => id === entry);
	const identity = parseRowKey(key);
	const misbound =
		identity?.kind === "hosted" &&
		listed !== undefined &&
		(identity.provider !== listed.kind || curatedUnder(listed.kind, identity.id));
	if (!testedUnder(key, entry) || misbound) return "notRecordable";
	if (listed === undefined) return "missing";
	const parsed = parseTestRecord(record);
	if (parsed === undefined) return "badRecord";
	const { added } = registryFor(stored, entry);
	if (!passed(parsed) || added.includes(key)) return { record: parsed };
	return { record: parsed, added: withAdded(stored, entry, [...added, key]) };
}

/** An entry that adds none is left out. */
function withAdded(stored: StoredRegistry, entry: string, keys: readonly string[]): StoredRegistry["added"] {
	const added = new Map(Object.entries(stored.added)).set(entry, [...keys]);
	return Object.fromEntries([...added].filter(([, each]) => each.length > 0));
}
