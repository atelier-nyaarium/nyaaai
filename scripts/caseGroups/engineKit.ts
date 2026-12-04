// Engine parts the engine and conversation cases share.

import { KINDS, type ProviderKind, parseRowKey } from "@nyaaai/agentic/engine";
import type { EntryCatalog } from "@nyaaai/agentic/provider/kind";
import type { ModelRow } from "@nyaaai/contract/shapes/model";
import type { KeyState, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import { rowOfKey } from "./catalogKit";
import { localRowOf } from "./localKit";

////////////////////////////////
//  Functions & Helpers

export function rowFor(key: string): ModelRow {
	return parseRowKey(key)?.kind === "local" ? localRowOf(key) : rowOfKey(key);
}

/** Every bound row, served as it is; only servers named by URL are listed over the network. */
const hostedCatalog = (
	name: ProviderKindName,
	rows: () => readonly ModelRow[],
	promptLimits: ReadonlyMap<string, number>,
): EntryCatalog => ({
	views: async () =>
		rows()
			.filter((row) => row.bindings[name] !== undefined)
			.map((row) => {
				const promptLimit = promptLimits.get(row.key);
				return {
					row,
					status: "ok" as const,
					efforts: [],
					hosts: [],
					...(promptLimit === undefined ? {} : { promptLimit }),
				};
			}),
	idle: async () => {},
});

/** The real kinds: checks answer `state`, hosted catalogs serve the registry's rows. */
export function stubbedKinds(
	rows: () => readonly ModelRow[],
	state: (kind: ProviderKindName) => KeyState,
	made: (catalog: EntryCatalog) => void = () => {},
	/** By row key. */
	promptLimits: ReadonlyMap<string, number> = new Map(),
): typeof KINDS {
	return Object.fromEntries(
		Object.values(KINDS).map((real): [string, ProviderKind] => [
			real.kind,
			{
				...real,
				check: async () => state(real.kind),
				catalog: (...given) => {
					const catalog =
						real.field === "url" ? real.catalog(...given) : hostedCatalog(real.kind, rows, promptLimits);
					made(catalog);
					return catalog;
				},
			},
		]),
	) as typeof KINDS;
}
