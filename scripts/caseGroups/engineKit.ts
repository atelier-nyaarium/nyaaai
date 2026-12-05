// Engine parts the engine and conversation cases share.

import { KINDS, type ProviderKind, parseRowKey } from "@nyaaai/agentic/engine";
import type { EntryCatalog } from "@nyaaai/agentic/provider/kind";
import type { ModelRow, Price } from "@nyaaai/contract/shapes/model";
import type { KeyState, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import type { ApiFamily } from "@nyaaai/contract/shapes/step";
import { rowOfKey } from "./catalogKit";
import { localRowOf } from "./localKit";

////////////////////////////////
//  Interfaces & Types

/** What the hosted catalogs say of each model, by kind and row key ("opencode openai/gpt-6-luna"), else by row key. */
export interface Hosted {
	promptLimits?: Readonly<Record<string, number>>;
	/** Each price tier's first prompt token; a keyed model is priced. */
	promptTiers?: Readonly<Record<string, readonly number[]>>;
	outputLimits?: Readonly<Record<string, number>>;
	/** The binding's API family; a keyed model has bare facts. */
	apis?: Readonly<Record<string, ApiFamily>>;
}

////////////////////////////////
//  Functions & Helpers

export function rowFor(key: string): ModelRow {
	return parseRowKey(key)?.kind === "local" ? localRowOf(key) : rowOfKey(key);
}

/** One and two dollars a million tokens, in every tier. */
const pricedAt = (tiers: readonly number[]): Price => ({
	prompt: [1, 1],
	completion: [2, 2],
	tiers: tiers.map((minPromptTokens) => ({ minPromptTokens, prompt: 1, completion: 2 })),
});

/** Every bound row, served as it is; only servers named by URL are listed over the network. */
const hostedCatalog = (name: ProviderKindName, rows: () => readonly ModelRow[], hosted: Hosted): EntryCatalog => ({
	views: async () =>
		rows()
			.filter((row) => row.bindings[name] !== undefined)
			.map((row) => {
				const keyed = <T>(map: Readonly<Record<string, T>> | undefined): T | undefined =>
					map?.[`${name} ${row.key}`] ?? map?.[row.key];
				const promptLimit = keyed(hosted.promptLimits);
				const tiers = keyed(hosted.promptTiers);
				const outputLimit = keyed(hosted.outputLimits);
				const family = keyed(hosted.apis);
				return {
					row,
					status: "ok" as const,
					efforts: [],
					hosts: [],
					...(promptLimit === undefined ? {} : { promptLimit }),
					...(outputLimit === undefined ? {} : { outputLimit }),
					...(tiers === undefined ? {} : { price: pricedAt(tiers) }),
					...(family === undefined ? {} : { api: { family, structured: false, choice: [], strict: false } }),
				};
			}),
	idle: async () => {},
});

/** The real kinds: checks answer `state`, hosted catalogs serve the registry's rows. */
export function stubbedKinds(
	rows: () => readonly ModelRow[],
	state: (kind: ProviderKindName) => KeyState,
	made: (catalog: EntryCatalog) => void = () => {},
	hosted: Hosted = {},
): typeof KINDS {
	return Object.fromEntries(
		Object.values(KINDS).map((real): [string, ProviderKind] => [
			real.kind,
			{
				...real,
				check: async () => state(real.kind),
				catalog: (...given) => {
					const catalog =
						real.field === "url" ? real.catalog(...given) : hostedCatalog(real.kind, rows, hosted);
					made(catalog);
					return catalog;
				},
			},
		]),
	) as typeof KINDS;
}
