// What every handoff reader shares.

import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import type { Handoff, HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import {
	CALLS_END,
	CALLS_START,
	cappedHandoff,
	GAP,
	HANDOFF_MAX_BYTES,
	OPENING_END,
	OPENING_START,
	paragraphs,
	shortInput,
	shortResult,
} from "./handoff";
import { handoffReady, handoffUnfinished } from "./prompts";

////////////////////////////////
//  Interfaces & Types

export type TextEdit = (text: string) => string;

export type Row = Record<string, unknown>;

export type HandoffCall = Extract<HandoffEntry, { kind: "call" }>;

export interface HandoffOptions {
	/** Where the original can be read. */
	path: string;
	/** Known secrets; each becomes `[key]` in every text. */
	secrets?: readonly string[];
	/** `HANDOFF_MAX_BYTES` when absent. */
	maxBytes?: number;
}

////////////////////////////////
//  Functions & Helpers

export const rowOf = (value: unknown): Row | undefined =>
	value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Row) : undefined;

export const rowsOf = (value: unknown): Row[] =>
	Array.isArray(value) ? value.filter((item): item is Row => rowOf(item) !== undefined) : [];

export function textAt(row: unknown, key: string): string | undefined {
	const value = rowOf(row)?.[key];
	return typeof value === "string" ? value : undefined;
}

export function cleanerOf(secrets: readonly string[] = []): TextEdit {
	const spellings = secrets.flatMap((secret) => secretSpellings(secret));
	return (text) => (spellings.length === 0 ? text : scrubSpellings(text, spellings));
}

/** Edits every text and key. */
function edited(value: unknown, edit: TextEdit): unknown {
	if (typeof value === "string") return edit(value);
	if (Array.isArray(value)) return value.map((item) => edited(item, edit));
	if (value === null || typeof value !== "object") return value;
	return Object.fromEntries(Object.entries(value).map(([key, item]) => [edit(key), edited(item, edit)]));
}

export const wholeInput = (input: unknown, clean: TextEdit): string =>
	typeof input === "string" ? clean(input) : stringifyJson(edited(input ?? {}, clean));

export const callInput = (input: unknown, clean: TextEdit): string => shortInput(wholeInput(input, clean));

export const callResult = (text: string, clean: TextEdit): string => shortResult(clean(text));

export const isCallRecord = (text: string): boolean => text.startsWith(CALLS_START) && text.endsWith(CALLS_END);

/** A record of calls becomes the calls again. */
function unrecorded(entry: HandoffEntry, clean: TextEdit): HandoffEntry[] {
	if (entry.kind !== "message" || !isCallRecord(entry.text)) return [entry];
	const [, ...lines] = entry.text.slice(CALLS_START.length, -CALLS_END.length).split("\n");
	const calls = lines.flatMap((line): HandoffEntry[] => {
		const row = parseJson(line);
		const name = textAt(row, "name");
		const input = textAt(row, "input");
		const result = textAt(row, "result");
		if (name === undefined || input === undefined) return [];
		return [
			{
				kind: "call",
				name: clean(name),
				input: callInput(input, clean),
				...(result === undefined ? {} : { result: callResult(result, clean) }),
			},
		];
	});
	return calls.length > 0 && calls.length === lines.length ? calls : [entry];
}

/** Absent when no opening starts the text. */
function afterOpening(text: string): string | undefined {
	const end = text.startsWith(OPENING_START) ? text.indexOf(OPENING_END) : -1;
	if (end < 0) return undefined;
	const rest = text.slice(end + OPENING_END.length);
	return rest.startsWith(GAP) ? rest.slice(GAP.length) : rest;
}

/** A writer's last words, off the last answer. */
function withoutStop(entries: HandoffEntry[]): HandoffEntry[] {
	const last = entries.at(-1);
	if (last?.kind !== "answer") return entries;
	if (last.text === handoffUnfinished) return entries.slice(0, -1);
	const end = GAP + handoffUnfinished;
	if (!last.text.endsWith(end)) return entries;
	return [...entries.slice(0, -1), { ...last, text: last.text.slice(0, -end.length) }];
}

/** Takes a writer's own words out; the rest of its opening is the summary. */
function unseeded(handoff: Handoff): Handoff {
	const { from, summary, entries, unfinished, ...more } = handoff;
	const first = entries[0];
	const summed = summary === undefined ? undefined : afterOpening(summary);
	const asked = summed === undefined && first?.kind === "message" ? afterOpening(first.text) : undefined;
	if (summed === undefined && asked === undefined) return handoff;

	const texts = (summed === undefined ? [summary, asked] : [summed]).flatMap((text) => (text ? [text] : []));
	const talk = summed === undefined ? entries.slice(1) : entries;
	const said = withoutStop(talk);
	const isReady = said[0]?.kind === "answer" && said[0].text === handoffReady;
	return {
		from,
		...(texts.length === 0 ? {} : { summary: paragraphs(texts) }),
		entries: isReady ? said.slice(1) : said,
		...more,
		unfinished: unfinished || said !== talk,
	};
}

export const unreadable = (): HandoffRefused => ({
	ok: false,
	reason: "unreadable_rows",
	detail: "The session file has a damaged row.",
});

export function madeHandoff(
	held: Omit<Handoff, "left">,
	clean: TextEdit,
	maxBytes = HANDOFF_MAX_BYTES,
): HandoffMade | HandoffRefused {
	const entries = held.entries.flatMap((entry) => unrecorded(entry, clean));
	const handoff = unseeded({ ...held, entries, left: 0 });
	if (handoff.summary === undefined && handoff.entries.length === 0)
		return { ok: false, reason: "no_conversation", detail: "The session file holds no conversation." };
	return { ok: true, handoff: cappedHandoff(handoff, maxBytes) };
}
