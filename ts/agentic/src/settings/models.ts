// What the settings show of the models.

import type {
	BrowseModel,
	ModelRow,
	ModelUse,
	ModelView,
	Price,
	StoredRegistry,
	TestRecord,
	Via,
} from "@nyaaai/contract/shapes/model";
import type { KeyReach, ProviderEntry } from "@nyaaai/contract/shapes/provider";
import type { Effort } from "@nyaaai/contract/shapes/step";
import {
	failedGate,
	modelList,
	passed,
	type RegistrySettings,
	registryFor,
	registryOf,
	select,
} from "../models/registry";
import { parseRowKey, shownId } from "../models/rowKey";
import { runEffort } from "../models/view";
import type { ResolvedOption, Served } from "../provider/resolver";
import { tokensText, usd } from "../usage/text";
import { type RefusalCode, statusText } from "./text";

////////////////////////////////
//  Interfaces & Types

/** A use's pick as a host stores it. */
export interface StoredPick {
	key: string;
	effort?: Effort;
}

export interface ModelPick {
	/** Absent when nothing can serve it. */
	picked?: string;
	/** The stored key is not on the list. */
	marked: boolean;
	/** Effort sent, if any. */
	effort?: Effort;
}

export interface ModelOption {
	key: string;
	label: string;
	via: Via;
	/** Price, context and provider. */
	facts: string;
	/** Lowest first. */
	efforts: Effort[];
}

export interface TableRow {
	key: string;
	display: string;
	label: string;
	via?: Via;
	/** The entry whose test added it. */
	addedBy?: string;
	/** Its family is not hidden. */
	shown: boolean;
	status: ModelView["status"];
	/** Why it may not serve. */
	warning?: string;
	context?: number;
	/** USD per million tokens, low and high. */
	prompt?: Price["prompt"];
	completion?: Price["completion"];
	/** Unknown is false. */
	tools: boolean;
	schema: boolean;
	reasoning: boolean;
	cache: TestRecord["cache"];
}

export interface TableGroup {
	/** Absent for hosted models. */
	entry?: string;
	label: string;
	rows: TableRow[];
}

/** A passed model is added. */
export type TestVerdict = { kind: "passed" } | { kind: "failed"; gate: NonNullable<ReturnType<typeof failedGate>> };

export interface RecordView extends Pick<TestRecord, "checks" | "cache" | "cost" | "date"> {
	verdict: TestVerdict;
	/** Still added. */
	added: boolean;
	estimated: boolean;
}

////////////////////////////////
//  Constants

const DOT = " \u{b7} ";

////////////////////////////////
//  Functions & Helpers

/** The served rows a use's list keeps. */
export function servedList(options: readonly ResolvedOption[], use: ModelUse, registry: RegistrySettings): Served[] {
	const views = options.map((option) => option.view);
	const kept = new Set(modelList(views, use, registry).map((view) => view.row.key));
	return options.filter((option): option is Served => option.via !== undefined && kept.has(option.key));
}

/** A gone local pick never falls back. */
export function pickOf(stored: StoredPick, list: readonly Served[]): ModelPick {
	const { key } = stored;
	if (parseRowKey(key)?.kind === "local" && !list.some((option) => option.key === key)) return { marked: true };
	const views = list.map((option) => option.view);
	const { id, marked } = select(key, views);
	const effort = runEffort(list.find((option) => option.key === id)?.view, stored.effort);
	return { ...(id === undefined ? {} : { picked: id }), marked, ...(effort === undefined ? {} : { effort }) };
}

/** A served row as a pick lists it. */
export function modelOption({ key, view, via }: Served): ModelOption {
	const { price, promptLimit } = view;
	const facts = [
		...(typeof price === "object" ? [`${usd(price.prompt[0])} / ${usd(price.completion[0])}`] : []),
		...(promptLimit === undefined ? [] : [tokensText(promptLimit)]),
		via.label,
	];
	return { key, label: view.row.label, via, facts: facts.join(DOT), efforts: view.efforts };
}

/** Curated and added rows: hosted first, then one group per local entry. */
export function modelTable(
	options: readonly ResolvedOption[],
	stored: StoredRegistry,
	entries: readonly Pick<ProviderEntry, "id" | "label">[],
): TableGroup[] {
	const registry = registryOf(stored, entries);
	const hosted: TableGroup = { label: "Hosted", rows: [] };
	const local = new Map<string, TableGroup>();
	const groupOf = ({ identity }: ModelRow): TableGroup => {
		const entry = identity.kind === "local" ? entries.find(({ id }) => id === identity.entry) : undefined;
		if (entry === undefined) return hosted;
		const group = local.get(entry.id) ?? { entry: entry.id, label: entry.label, rows: [] };
		local.set(entry.id, group);
		return group;
	};
	for (const option of options) {
		const { row } = option.view;
		const addedBy = entries.find(({ id }) => registryFor(stored, id).added.includes(row.key))?.id;
		if (row.identity.kind === "curated" || addedBy !== undefined)
			groupOf(row).rows.push(tableRow(option, registry, addedBy));
	}
	return [hosted, ...local.values()].filter((group) => group.rows.length > 0);
}

function tableRow({ view, via }: ResolvedOption, registry: RegistrySettings, addedBy: string | undefined): TableRow {
	const { row, price, promptLimit, status } = view;
	const curated = row.identity.kind === "curated";
	const warning = statusText(view);
	return {
		key: row.key,
		display: shownId(row.identity),
		label: row.label,
		...(via === undefined ? {} : { via }),
		...(addedBy === undefined ? {} : { addedBy }),
		shown: !registry.hidden.has(row.family),
		status,
		...(warning === "" ? {} : { warning }),
		...(promptLimit === undefined ? {} : { context: promptLimit }),
		...(typeof price === "object" ? { prompt: price.prompt, completion: price.completion } : {}),
		// A test needs tool hosts.
		tools: curated || status === "ok",
		schema: row.schema,
		reasoning: row.reasoning,
		cache: (curated ? view.cache : registry.tested.get(row.key)?.cache) ?? row.cache,
	};
}

export function testVerdict(record: Pick<TestRecord, "checks">): TestVerdict {
	const gate = failedGate(record.checks);
	return gate === undefined ? { kind: "passed" } : { kind: "failed", gate };
}

/** Records by listed entry, then row key. */
export function recordViews(
	stored: StoredRegistry,
	entries: readonly Pick<ProviderEntry, "id">[],
): Record<string, Record<string, RecordView>> {
	return Object.fromEntries(
		entries.map(({ id }) => {
			const { tested, added } = registryFor(stored, id);
			const views = [...tested].map(([key, record]): [string, RecordView] => {
				const { checks, cache, cost, date } = record;
				const estimated = record.estimated === true;
				const verdict = testVerdict(record);
				return [key, { verdict, added: added.includes(key), checks, cache, cost, estimated, date }];
			});
			return [id, Object.fromEntries(views)];
		}),
	);
}

/** Why a listed model cannot be tested, judged before its key; undefined: not listed. */
export function testRefusal(model: BrowseModel | undefined, registry: RegistrySettings): RefusalCode | null {
	if (model === undefined || model.curated) return "untestable";
	const record = registry.tested.get(model.id);
	if (record !== undefined && (model.retestable !== true || passed(record))) return "untestable";
	if (model.tools === "none") return "noTools";
	return model.tools === "noZdrHost" ? "noZdrHost" : null;
}

/** Why a key cannot pay for a test. */
export function reachRefusal(reach: KeyReach): RefusalCode | null {
	if (reach === "ok") return null;
	return reach === "unreachable" ? "unreachable" : "noKey";
}
