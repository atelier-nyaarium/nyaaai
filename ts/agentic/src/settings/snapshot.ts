// The shared settings screen's data in one value.

import type { ModelUse, StoredRegistry } from "@nyaaai/contract/shapes/model";
import type { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import type { ModelsView, SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { registryOf } from "../models/registry";
import type { ResolvedOption } from "../provider/resolver";
import { modelOption, modelTable, pickOf, recordViews, type StoredPick, servedList } from "./models";

////////////////////////////////
//  Interfaces & Types

/** One use's rows and its stored pick. */
export interface UseChoices {
	use: ModelUse;
	/** The resolver's `rows(use)`. */
	options: readonly ResolvedOption[];
	stored: StoredPick;
}

export interface SnapshotParts extends Pick<SettingsSnapshot, "providers" | "kinds" | "zdrOnly" | "test"> {
	entries: readonly Pick<ProviderEntry, "id" | "label">[];
	stored: StoredRegistry;
	/** In screen order; null until the rows load. */
	uses: readonly UseChoices[] | null;
}

////////////////////////////////
//  Functions & Helpers

/** The table shows the rows of the first use that hides families. */
function modelsView(uses: readonly UseChoices[], { stored: registry, entries }: SnapshotParts): ModelsView {
	const merged = registryOf(registry, entries);
	const shown = uses.find(({ use }) => use.hides) ?? uses[0];
	return {
		uses: uses.map(({ use, options, stored }) => {
			const list = servedList(options, use, merged);
			return { use: use.name, options: list.map(modelOption), pick: pickOf(stored, list) };
		}),
		table: modelTable(shown?.options ?? [], registry, entries),
	};
}

export function settingsSnapshot(parts: SnapshotParts): SettingsSnapshot {
	const { providers, kinds, uses, zdrOnly, test } = parts;
	return {
		providers,
		kinds,
		models: uses === null ? null : modelsView(uses, parts),
		records: recordViews(parts.stored, parts.entries),
		zdrOnly,
		test,
	};
}
