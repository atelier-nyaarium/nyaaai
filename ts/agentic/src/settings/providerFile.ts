// The provider list as a file. It holds no key.

import type { Ids } from "@nyaaai/contract/id";
import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import type { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { parseUrl } from "@nyaaai/contract/url";
import { parseEntry } from "../provider/entry";
import { identityOf } from "../provider/incarnation";
import type { Planned } from "./providerList";

////////////////////////////////
//  Constants

export const PROVIDER_FILE_VERSION = 1;

////////////////////////////////
//  Functions & Helpers

/** Without credentials, query or fragment. */
function bareUrl(text: string): string {
	const url = parseUrl(text);
	return url === undefined ? text : `${url.origin}${url.path}`;
}

/** An entry that would not read back is left out. */
export function exportProviders(entries: readonly ProviderEntry[]): string {
	const providers = entries.flatMap((each) => {
		const entry = parseEntry(each.url === undefined ? each : { ...each, url: bareUrl(each.url) });
		if (entry === undefined) return [];
		const { id, kind, label, plan, url, extraUsage } = entry;
		return [
			{
				id,
				kind,
				label,
				...(plan === undefined ? {} : { plan }),
				...(url === undefined ? {} : { url }),
				...(extraUsage === undefined ? {} : { extraUsage }),
			},
		];
	});
	return stringifyJson({ version: PROVIDER_FILE_VERSION, providers });
}

/** Undefined unless every entry reads. */
function readFile(text: string): ProviderEntry[] | undefined {
	const value = parseJson(text);
	if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
	const file = value as Record<string, unknown>;
	const rows = file["providers"];
	if (file["version"] !== PROVIDER_FILE_VERSION || !Array.isArray(rows)) return undefined;
	const entries: ProviderEntry[] = [];
	for (const row of rows) {
		const entry = parseEntry(row);
		if (entry === undefined) return undefined;
		entries.push(entry);
	}
	return entries;
}

/** Adds what is not listed, after the stored entries; a taken id is replaced. */
export function importProviders(stored: readonly ProviderEntry[], text: string, ids: Ids): Planned {
	const file = readFile(text);
	if (file === undefined) return "invalid";
	const listed = new Set(stored.map(identityOf));
	const taken = new Set(stored.map(({ id }) => id));
	const added = file.flatMap((entry): ProviderEntry[] => {
		if (listed.has(identityOf(entry))) return [];
		let { id } = entry;
		while (taken.has(id)) id = ids.newId();
		taken.add(id);
		return [{ ...entry, id }];
	});
	return [...stored, ...added];
}
