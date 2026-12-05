// A catalog's view of one model.

import type { ModelRow, ModelView, PriceTier } from "@nyaaai/contract/shapes/model";
import type { ApiFacts, CodecFacts, Effort } from "@nyaaai/contract/shapes/step";
import { resolveEffort } from "../effort";

////////////////////////////////
//  Constants

/** A view without an API reads as one with no capabilities. */
const NO_API: ApiFacts = { family: "chat-completions", structured: false, choice: [], strict: false };

////////////////////////////////
//  Functions & Helpers

export function unknownView(row: ModelRow): ModelView {
	return { row, status: "unknown", efforts: [], hosts: [] };
}

/** Listed tiers; none when unpriced. */
export function tiersOf(view: Pick<ModelView, "price"> | undefined): readonly PriceTier[] | undefined {
	return typeof view?.price === "object" ? view.price.tiers : undefined;
}

/** A whole limit; none if not finite or below one, capped at the safe maximum. */
export function usableLimit(limit: number | undefined): number | undefined {
	if (limit === undefined || !Number.isFinite(limit) || limit < 1) return undefined;
	return Math.min(Math.floor(limit), Number.MAX_SAFE_INTEGER);
}

/** What a Chat codec reads of a view. */
export function codecFactsOf(view: ModelView | undefined): CodecFacts | undefined {
	if (view === undefined) return undefined;
	const outputLimit = usableLimit(view.outputLimit);
	return {
		api: view.api ?? NO_API,
		efforts: view.efforts,
		...(outputLimit === undefined ? {} : { outputLimit }),
		...(view.price === "free" ? { free: true } : {}),
	};
}

/** None for missing inputs; unknown rows send the wish for reasoning models only. */
export function runEffort(view: ModelView | undefined, wanted: Effort | undefined): Effort | undefined {
	if (view === undefined || wanted === undefined) return undefined;
	if (view.status === "unknown") return view.row.reasoning ? wanted : undefined;
	return resolveEffort(view.efforts, wanted);
}

/** The promise, or the signal's reason once it aborts. */
export function raced<T>(promise: Promise<T>, signal: AbortSignal | undefined): Promise<T> {
	if (signal === undefined) return promise;
	if (signal.aborted) {
		// What it fails with later is dropped.
		promise.catch(() => {});
		return Promise.reject(signal.reason);
	}
	return new Promise<T>((resolve, reject) => {
		const stop = () => reject(signal.reason);
		signal.addEventListener("abort", stop, { once: true });
		promise.then(resolve, reject).finally(() => signal.removeEventListener("abort", stop));
	});
}
