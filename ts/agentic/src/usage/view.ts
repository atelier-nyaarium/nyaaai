// Usage by feature and model, as a screen lists it.

import { compareText } from "@nyaaai/contract/order";
import type { UsageAsk, UsageModelRow, UsageRecord, UsageRequestRow, UsageView } from "@nyaaai/contract/shapes/usage";
import { type Feature, KNOWN_FEATURES } from "./meter";

////////////////////////////////
//  Interfaces & Types

/** A stored model key, named. */
export interface UsageName {
	/** One key per model. */
	key: string;
	label?: string;
	/** The model id a person reads. */
	display: string;
}

/** One row's records, newest first. */
interface Held {
	name: UsageName;
	entry: string | null;
	records: UsageRecord[];
}

////////////////////////////////
//  Constants

/** Requests listed for the open row. */
const REQUESTS_SHOWN = 100;

////////////////////////////////
//  Functions & Helpers

function median(values: readonly number[]): number | null {
	if (values.length === 0) return null;
	const sorted = [...values].sort((a, b) => a - b);
	const middle = Math.floor(sorted.length / 2);
	return sorted.length % 2 === 1 ? (sorted[middle] ?? null) : ((sorted[middle - 1] ?? 0) + (sorted[middle] ?? 0)) / 2;
}

const failed = (record: UsageRecord) => record.failure !== undefined;

const answered = (record: UsageRecord) => !failed(record) && record.cancelled !== true;

const tokensIn = (record: UsageRecord) => record.stats?.in ?? record.in;

const tokensOut = (record: UsageRecord) => record.stats?.out ?? record.out;

/** A JSON answer arrives whole, so its first token is the whole request. */
const firstTokenOf = (record: UsageRecord) => record.first ?? record.ms;

/** Output tokens per second. */
function speedOf(record: UsageRecord): number | undefined {
	const out = tokensOut(record);
	if (out === undefined || out === 0) return undefined;
	const ms = record.stats?.generationMs ?? (record.first === undefined ? record.ms : record.ms - record.first);
	return ms > 0 ? out / (ms / 1000) : undefined;
}

/** Our first token past the provider's own. */
function routingOf(record: UsageRecord): number | null {
	const stats = record.stats;
	if (stats === undefined) return null;
	const theirs = record.first === undefined ? (stats.generationMs ?? stats.latencyMs) : stats.latencyMs;
	return theirs === undefined ? null : Math.max(0, firstTokenOf(record) - theirs);
}

const rowId = (model: string, entry: string | null | undefined) => `${model}\n${entry ?? ""}`;

/** The most common failure; a tie takes the first by code unit. */
function reasonOf(records: readonly UsageRecord[]): string | null {
	const counts = new Map<string, number>();
	for (const { failure } of records) {
		if (failure !== undefined) counts.set(failure, (counts.get(failure) ?? 0) + 1);
	}
	return [...counts].sort((a, b) => b[1] - a[1] || compareText(a[0], b[0]))[0]?.[0] ?? null;
}

function rowOf({ name, entry, records }: Held): UsageModelRow {
	const failures = records.filter(failed).length;
	const judged = records.filter((record) => failed(record) || record.cancelled !== true).length;
	const done = records.filter(answered);
	// Stats' cost prices a call recorded as unpriced.
	const priced = records.filter((record) => record.unpriced !== true || record.stats?.cost !== undefined);
	return {
		model: name.key,
		label: name.label ?? name.display,
		display: name.display,
		entry,
		via: entry === null ? null : (records.find((record) => record.label !== undefined)?.label ?? entry),
		calls: records.length,
		usd: priced.length === 0 ? null : priced.reduce((sum, record) => sum + (record.stats?.cost ?? record.cost), 0),
		estimated: records.some((record) => record.estimated === true && record.stats?.cost === undefined),
		in: records.reduce((sum, record) => sum + (tokensIn(record) ?? 0), 0),
		out: records.reduce((sum, record) => sum + (tokensOut(record) ?? 0), 0),
		firstTokenMs: median(done.map(firstTokenOf)),
		tokensPerSecond: median(done.flatMap((record) => speedOf(record) ?? [])),
		failed: failures,
		rate: judged === 0 ? 0 : failures / judged,
		reason: reasonOf(records),
	};
}

function requestOf(record: UsageRecord): UsageRequestRow {
	return {
		id: record.id,
		at: record.at,
		lane: record.lane ?? null,
		provider: record.stats?.provider ?? record.provider ?? null,
		in: tokensIn(record) ?? null,
		out: tokensOut(record) ?? null,
		firstTokenMs: answered(record) ? firstTokenOf(record) : null,
		routingMs: routingOf(record),
		finish:
			record.failure ?? (record.cancelled === true ? "cancelled" : (record.stats?.finish ?? record.finish ?? "")),
		failed: failed(record),
		app: record.app ?? null,
	};
}

/** The known features in order, then each other one in first-seen order. */
function featuresOf(records: readonly UsageRecord[]): UsageView["features"] {
	const counts = new Map<Feature, number>(KNOWN_FEATURES.map((feature) => [feature, 0]));
	for (const { feature } of records) counts.set(feature, (counts.get(feature) ?? 0) + 1);
	return [...counts].map(([feature, calls]) => ({ feature, calls }));
}

/** `records` newest first; `name` names a stored model key as the host's other lists do. */
export function usageView(
	records: readonly UsageRecord[],
	ask: UsageAsk,
	name: (model: string) => UsageName,
): UsageView {
	const byRow = new Map<string, Held>();
	for (const record of records) {
		if (record.feature !== ask.feature) continue;
		const named = name(record.model);
		const id = rowId(named.key, record.entry);
		const held = byRow.get(id);
		if (held === undefined) byRow.set(id, { name: named, entry: record.entry ?? null, records: [record] });
		else held.records.push(record);
	}
	const open = ask.model === null ? undefined : byRow.get(rowId(name(ask.model).key, ask.entry));
	const listed = (open?.records ?? []).filter((record) => !ask.failures || failed(record));
	return {
		features: featuresOf(records),
		feature: ask.feature,
		rows: [...byRow.values()]
			.map(rowOf)
			.sort(
				(a, b) => b.calls - a.calls || compareText(a.label, b.label) || compareText(a.via ?? "", b.via ?? ""),
			),
		open:
			open === undefined
				? null
				: {
						model: open.name.key,
						entry: open.entry,
						failures: ask.failures,
						requests: listed.slice(0, REQUESTS_SHOWN).map(requestOf),
						more: Math.max(0, listed.length - REQUESTS_SHOWN),
					},
	};
}
