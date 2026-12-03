// Usage amounts, features and failures as a person reads them.

import { fixedText, numberOfText, numberText, roundHalfUp } from "@nyaaai/contract/number";
import type { UsageModelRow } from "@nyaaai/contract/shapes/usage";
import type { Feature, KNOWN_FEATURES } from "./meter";

////////////////////////////////
//  Constants

const DOT = " \u{b7} ";

const FEATURE_TEXTS: Readonly<Record<(typeof KNOWN_FEATURES)[number], string>> = {
	chat: "Chat",
	analysis: "Analysis",
	wand: "Wand",
	tester: "Tester",
};

const FAILURE_TEXTS: Readonly<Record<string, string>> = {
	timedOut: "timed out",
	schemaMismatch: "schema",
	overloaded: "overloaded",
	providerOverloaded: "overloaded",
	keyMissing: "no key",
	keyRejected: "key rejected",
	spendLimit: "spend limit",
	refused: "refused",
	noZdrHost: "no zero-retention host",
	modelRetired: "retired",
	badRequest: "bad request",
	idle: "stalled",
	network: "network",
	truncated: "cut off",
	empty: "empty reply",
	stream: "stream error",
	error: "error",
};

////////////////////////////////
//  Functions & Helpers

function held(table: Readonly<Record<string, string>>, key: string): string | undefined {
	return Object.hasOwn(table, key) ? table[key] : undefined;
}

function isDigits(text: string): boolean {
	for (const unit of text) if (unit < "0" || unit > "9") return false;
	return text !== "";
}

export const usd = (value: number): string => `$${fixedText(value, 2)}`;

/** Four places under a cent. Unpriced is blank. */
export function spentText(value: number | null, estimated: boolean): string {
	if (value === null) return "";
	const shown = value === 0 ? "$0" : value >= 0.01 ? usd(value) : `$${fixedText(value, 4)}`;
	return `${estimated ? "~" : ""}${shown}`;
}

/** A test's spend. */
export function costText(value: number, estimated: boolean): string {
	return `${estimated ? "about " : ""}$${fixedText(value, 3)}`;
}

/** Millions use decimals; thousands round. */
export function tokensText(count: number): string {
	if (count >= 1_000_000) return `${numberText(numberOfText(fixedText(count / 1_000_000, 2)) as number)}M`;
	if (count >= 1_000) return `${numberText(roundHalfUp(count / 1_000))}k`;
	return numberText(count);
}

export function durationText(ms: number | null): string {
	if (ms === null) return "-";
	return ms < 1000 ? `${numberText(roundHalfUp(ms))} ms` : `${fixedText(ms / 1000, 1)} s`;
}

export function speedText(tokensPerSecond: number | null): string {
	return tokensPerSecond === null ? "-" : `${numberText(roundHalfUp(tokensPerSecond))} t/s`;
}

/** A recorded failure: a known code, an HTTP status, or the code itself. */
export function failureText(code: string): string {
	return held(FAILURE_TEXTS, code) ?? (isDigits(code) ? `HTTP ${code}` : code);
}

/** The share that failed, and the most common reason. */
export function failedText(row: Pick<UsageModelRow, "failed" | "rate" | "reason">): string {
	if (row.failed === 0) return "0%";
	return `${fixedText(row.rate * 100, 1)}%${row.reason === null ? "" : `${DOT}${failureText(row.reason)}`}`;
}

/** An unknown feature reads as its id. */
export const featureText = (feature: Feature): string => held(FEATURE_TEXTS, feature) ?? feature;
