// How much of a model's window a request may fill, and whether one fits.

import { stringifyJson } from "@nyaaai/contract/json";
import type { ModelView } from "@nyaaai/contract/shapes/model";
import type { CanonicalRequest, Turn } from "@nyaaai/contract/shapes/step";
import { tiersOf, usableLimit } from "../models/view";

////////////////////////////////
//  Interfaces & Types

/** What sizing reads of a view. */
export type SizedView = Pick<ModelView, "promptLimit" | "outputLimit" | "price">;

/** Every part of a request its size counts. */
export type PromptParts = Pick<CanonicalRequest, "system" | "summary" | "history" | "state" | "tools" | "schema">;

export interface Limit {
	/** The reply's reserve. A request sends it as `maxTokens`. */
	outputTokens: number;
	/** What a request may hold. */
	promptTokens: number;
	/** `promptTokens`, stopped below the first priced tier. */
	targetTokens: number;
}

/** A request's size, read once for every route. */
export interface Measured {
	chars: number;
	tokens: number;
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
/** A refused request weighs this share of its window. */
const REFUSED_SHARE = 1.1;
/** Most characters a room steps down to undo rounding. */
const ROUNDING_STEPS = 3;

////////////////////////////////
//  Functions & Helpers

const windowTokensOf = (view: SizedView | undefined): number => view?.promptLimit ?? DEFAULT_WINDOW_TOKENS;

const reserved = (tokens: number, windowTokens: number): number =>
	Math.min(tokens, Math.floor(windowTokens * RESERVE_SHARE));

/** The reserve stops at what the model can write. */
export function limitOf(view: SizedView | undefined): Limit {
	const windowTokens = windowTokensOf(view);
	const outputTokens = Math.min(
		reserved(windowTokens >= LARGE_WINDOW_TOKENS ? LARGE_OUTPUT_TOKENS : OUTPUT_TOKENS, windowTokens),
		usableLimit(view?.outputLimit) ?? Number.POSITIVE_INFINITY,
	);
	const promptTokens = windowTokens - outputTokens;
	const tier = tiersOf(view)?.find((candidate) => candidate.minPromptTokens > 0)?.minPromptTokens;
	// A prompt of exactly a tier's first token is billed at that tier.
	return { outputTokens, promptTokens, targetTokens: Math.min(promptTokens, (tier ?? Number.POSITIVE_INFINITY) - 1) };
}

/** What the pool leaves for rules and tools. */
export const fixedTokensOf = (view: SizedView | undefined): number => reserved(FIXED_TOKENS, windowTokensOf(view));

export function budgetOf(view: SizedView | undefined): Budget {
	const { targetTokens, outputTokens } = limitOf(view);
	const poolTokens = Math.max(0, targetTokens - fixedTokensOf(view));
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

/** A text slot adds its length. */
function promptChars(parts: PromptParts): number {
	return (
		stringifyJson(parts.tools ?? []).length +
		(parts.schema === undefined ? 0 : stringifyJson(parts.schema.json).length) +
		parts.system.reduce((sum, text) => sum + text.length, 0) +
		(parts.summary?.length ?? 0) +
		(parts.state?.length ?? 0) +
		historyChars(parts.history)
	);
}

////////////////////////////////
//  Classes

/** The one judge of whether a request fits a route. Its rate is characters per prompt token, from the last request a provider billed. */
export class RequestSizer {
	private charsPerToken = DEFAULT_CHARS_PER_TOKEN;

	measure(parts: PromptParts): Measured {
		const chars = promptChars(parts);
		return { chars, tokens: this.estimate(chars) };
	}

	/** The request leaves the window its reply reserve. */
	fits(view: SizedView | undefined, measured: Measured): boolean {
		return measured.tokens <= limitOf(view).promptTokens;
	}

	/** The longest text one empty slot of `around` may take, below the first priced tier. */
	room(view: SizedView | undefined, around: PromptParts): number {
		const { targetTokens } = limitOf(view);
		const base = promptChars(around);
		let chars = this.charsOf(targetTokens) - base;
		// Rounding may pass the target by a character or two.
		for (let step = 0; step < ROUNDING_STEPS && chars > 0 && this.estimate(base + chars) > targetTokens; step++)
			chars--;
		return chars > 0 && this.estimate(base + chars) <= targetTokens ? chars : 0;
	}

	/** Learns from a whole billed token or more. */
	observe(measured: Measured, inputTokens: number): void {
		if (measured.chars > 0 && Number.isFinite(inputTokens) && inputTokens >= 1)
			this.charsPerToken = measured.chars / inputTokens;
	}

	/** A route refused the request as too long. */
	refused(measured: Measured, view: SizedView | undefined): void {
		this.observe(measured, Math.ceil(windowTokensOf(view) * REFUSED_SHARE));
	}

	/** For a share of a pool. A request is judged by `fits`. */
	estimate(chars: number): number {
		return Math.ceil(chars / this.charsPerToken);
	}

	charsOf(tokens: number): number {
		return Math.floor(tokens * this.charsPerToken);
	}

	/** Learns apart from this one. */
	copy(): RequestSizer {
		const made = new RequestSizer();
		made.charsPerToken = this.charsPerToken;
		return made;
	}
}
