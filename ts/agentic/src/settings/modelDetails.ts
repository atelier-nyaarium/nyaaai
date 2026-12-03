// Model details, held while their entry stands.

import type { BrowseDetail } from "@nyaaai/contract/shapes/model";
import { parseRowKey, servedIdOf } from "../models/rowKey";
import type { Incarnation } from "../provider/incarnation";
import type { Browser } from "../provider/kind";

////////////////////////////////
//  Classes

/** A changed or removed entry drops its details. */
export class ModelDetails {
	private readonly held = new WeakMap<Incarnation, Map<string, Promise<BrowseDetail | null>>>();

	/** Null: did not load, and the next read retries. Undefined: the entry changed or left. */
	async read(incarnation: Incarnation, browser: Browser, key: string): Promise<BrowseDetail | null | undefined> {
		if (!incarnation.live) return undefined;
		const details = this.held.get(incarnation) ?? new Map<string, Promise<BrowseDetail | null>>();
		this.held.set(incarnation, details);
		let reading = details.get(key);
		if (reading === undefined) {
			reading = readDetail(browser, key).catch(() => null);
			details.set(key, reading);
		}
		const detail = await reading;
		if (detail === null && details.get(key) === reading) details.delete(key);
		return incarnation.live ? detail : undefined;
	}
}

////////////////////////////////
//  Functions & Helpers

/** Only a listed model is asked for. */
async function readDetail(browser: Browser, key: string): Promise<BrowseDetail | null> {
	const identity = parseRowKey(key);
	if (identity === undefined || identity.kind === "curated") return null;
	if (!(await browser.list())?.some(({ id }) => id === key)) return null;
	// Each kind bounds its own read.
	return (await browser.detail(servedIdOf(identity), new AbortController().signal)) ?? null;
}
