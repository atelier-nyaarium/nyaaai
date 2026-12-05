// How much of a model's window a conversation's history may fill, and its size in characters.

import { stringifyJson } from "@nyaaai/contract/json";
import type { ModelView } from "@nyaaai/contract/shapes/model";
import type { CanonicalRequest, Turn } from "@nyaaai/contract/shapes/step";
import { tiersOf } from "../models/view";

////////////////////////////////
//  Interfaces & Types

/** What sizing reads of a view. */
export type SizedView = Pick<ModelView, "promptLimit" | "price">;

export interface Window {
	promptTokens: number;
	outputTokens: number;
}

export interface Budget {
	/** History past this rotates. */
	poolTokens: number;
	/** What a rotation keeps. */
	keepTokens: number;
	summaryTokens: number;
	restoreTokens?: number;
}

////////////////////////////////
//  Constants

const DEFAULT_CHARS_PER_TOKEN = 4;
const DEFAULT_WINDOW_TOKENS = 128_000;
/** Rules and tools. */
const FIXED_TOKENS = 32_000;
/** Reply and summary output. */
const OUTPUT_TOKENS = 32_000;
const LARGE_OUTPUT_TOKENS = 64_000;
const LARGE_WINDOW_TOKENS = 900_000;
/** Caps each reserve on a small window. */
const RESERVE_SHARE = 0.25;
const SUMMARY_SHARE = 0.1;
const RESTORE_SHARE = 0.1;
const KEEP_SHARE = 0.1;
/** Per-request reminder token cap. */
const FLOATING_TOKENS = 1000;
const FLOATING_SHARE = 0.05;

////////////////////////////////
//  Functions & Helpers

export const windowTokensOf = (view: SizedView | undefined): number => view?.promptLimit ?? DEFAULT_WINDOW_TOKENS;

const reserved = (tokens: number, windowTokens: number): number =>
	Math.min(tokens, Math.floor(windowTokens * RESERVE_SHARE));

/** The prompt stops below the first priced tier. */
export function windowOf(view: SizedView | undefined): Window {
	const windowTokens = windowTokensOf(view);
	const outputTokens = reserved(
		windowTokens >= LARGE_WINDOW_TOKENS ? LARGE_OUTPUT_TOKENS : OUTPUT_TOKENS,
		windowTokens,
	);
	const tier = tiersOf(view)?.find((candidate) => candidate.minPromptTokens > 0)?.minPromptTokens;
	return { promptTokens: Math.min(windowTokens - outputTokens, tier ?? Number.POSITIVE_INFINITY), outputTokens };
}

/** A prompt of `tokens` leaves the window room for the reply. */
export const fitsWindow = (view: SizedView | undefined, tokens: number): boolean =>
	tokens + windowOf(view).outputTokens <= windowTokensOf(view);

/** What the pool leaves for rules and tools. */
export const fixedTokensOf = (view: SizedView | undefined): number => reserved(FIXED_TOKENS, windowTokensOf(view));

export function budgetOf(view: SizedView | undefined): Budget {
	const { promptTokens, outputTokens } = windowOf(view);
	const poolTokens = Math.max(0, promptTokens - fixedTokensOf(view));
	return {
		poolTokens,
		keepTokens: Math.floor(poolTokens * KEEP_SHARE),
		summaryTokens: Math.min(Math.floor(poolTokens * SUMMARY_SHARE), outputTokens),
		restoreTokens: Math.floor(poolTokens * RESTORE_SHARE),
	};
}

/** Reminders use at most 5% of the pool. */
export const floatingTokensOf = (budget: Pick<Budget, "poolTokens">): number =>
	Math.min(FLOATING_TOKENS, Math.floor(budget.poolTokens * FLOATING_SHARE));

/** The candidate with the smallest pool; the first on a tie. */
export function tightest<V extends SizedView>(candidates: readonly [{ view: V }, ...{ view: V }[]]): V {
	let least = candidates[0].view;
	for (const { view } of candidates) if (budgetOf(view).poolTokens < budgetOf(least).poolTokens) least = view;
	return least;
}

/** Wire characters of turns. */
export function historyChars(turns: readonly Turn[]): number {
	let chars = 0;
	for (const turn of turns) {
		if (turn.role === "user") {
			chars += turn.text.length;
			continue;
		}
		for (const part of turn.parts) {
			if (part.kind === "text") chars += part.text.length;
			else if (part.kind === "call") chars += part.name.length + part.arguments.length;
			else if (part.kind === "result") chars += part.output.length;
			else chars += stringifyJson(part).length;
		}
	}
	return chars;
}

/** What the estimator reads of a request. */
export function promptChars(
	request: Pick<CanonicalRequest, "system" | "summary" | "history" | "state" | "tools" | "schema">,
): number {
	return (
		stringifyJson(request.tools ?? []).length +
		(request.schema === undefined ? 0 : stringifyJson(request.schema.json).length) +
		request.system.reduce((sum, text) => sum + text.length, 0) +
		(request.summary?.length ?? 0) +
		(request.state?.length ?? 0) +
		historyChars(request.history)
	);
}

////////////////////////////////
//  Classes

/** Characters per prompt token, from the last request a provider billed. */
export class TokenEstimator {
	private charsPerToken = DEFAULT_CHARS_PER_TOKEN;

	observe(chars: number, promptTokens: number): void {
		if (chars > 0 && promptTokens > 0) this.charsPerToken = chars / promptTokens;
	}

	estimate(chars: number): number {
		return Math.ceil(chars / this.charsPerToken);
	}

	charsOf(tokens: number): number {
		return Math.floor(tokens * this.charsPerToken);
	}

	/** Learns apart from this one. */
	copy(): TokenEstimator {
		const made = new TokenEstimator();
		made.charsPerToken = this.charsPerToken;
		return made;
	}
}
