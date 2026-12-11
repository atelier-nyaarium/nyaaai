// Conversation handoffs, from any backend.

import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { Handoff, HandoffEntry } from "@nyaaai/contract/shapes/handoff";
import { utf8Length } from "@nyaaai/contract/text";
import {
	handoffAssistant,
	handoffCall,
	handoffEnd,
	handoffFiles,
	handoffFinished,
	handoffFrame,
	handoffLeft,
	handoffOpenCall,
	handoffOpenResult,
	handoffOrigin,
	handoffReady,
	handoffSource,
	handoffSummary,
	handoffTitle,
	handoffUnfinished,
	handoffUser,
} from "./prompts";

export type {
	Handoff,
	HandoffEntry,
	HandoffMade,
	HandoffRefusal,
	HandoffRefused,
	HandoffSource,
} from "@nyaaai/contract/shapes/handoff";

////////////////////////////////
//  Interfaces & Types

/** Messages in a row, then what followed. */
interface HandoffTurn {
	asked: string[];
	replied: string[];
}

/** A past tool call, as a CLI's own session holds one. */
export interface SeedCall {
	name: string;
	input: Record<string, unknown>;
	/** `handoffOpenResult` when it never finished. */
	result: string;
	/** Failed, or never finished. */
	failed: boolean;
	/** It never finished. */
	open: boolean;
}

/** An answer is the assistant's, with the calls it made; the rest is the user's. */
export type SeedTurn =
	| { kind: "opening" | "message"; text: string }
	| { kind: "answer"; text: string; calls: SeedCall[] };

/** Cleans one text. */
export type TextEdit = (text: string) => string;

////////////////////////////////
//  Constants

export const HANDOFF_MAX_BYTES = 400_000;

export const GAP = "\n\n";
/** Tags no person types. */
export const OPENING_START = "<nyaaai-handoff>\n";
export const OPENING_END = "\n</nyaaai-handoff>";

////////////////////////////////
//  Functions & Helpers

const textBytes = (entry: HandoffEntry): number =>
	entry.kind === "call"
		? utf8Length(entry.name) + utf8Length(entry.input) + utf8Length(entry.result ?? "")
		: utf8Length(entry.text);

/** Empties the oldest results, then the oldest inputs, then leaves out the oldest entries. The last message and what follows it stay. */
export function cappedHandoff(handoff: Handoff, maxBytes: number): Handoff {
	const entries = handoff.entries.map((entry) => ({ ...entry }));
	const last = entries.findLastIndex((entry) => entry.kind === "message");
	const free = entries.slice(0, last < 0 ? entries.length : last);
	let bytes = entries.reduce((sum, entry) => sum + textBytes(entry), utf8Length(handoff.summary ?? ""));

	for (const part of ["result", "input"] as const) {
		for (const entry of free) {
			if (bytes <= maxBytes) break;
			if (entry.kind !== "call" || entry[part] === undefined) continue;
			bytes -= utf8Length(entry[part]);
			entry[part] = "";
		}
	}
	let left = 0;
	for (const entry of free) {
		if (bytes <= maxBytes) break;
		bytes -= textBytes(entry);
		left += 1;
	}
	return { ...handoff, entries: entries.slice(left), left: handoff.left + left };
}

/** Its text cannot close the fence. */
function fenced(text: string): string {
	let longest = 2;
	let run = 0;
	for (const char of text) {
		run = char === "`" ? run + 1 : 0;
		longest = Math.max(longest, run);
	}
	const fence = "`".repeat(longest + 1);
	return `${fence}\n${text}\n${fence}`;
}

function entryText(entry: HandoffEntry): string {
	if (entry.kind === "answer") return entry.text;
	if (entry.kind === "message")
		return entry.origin === undefined
			? entry.text
			: handoffOrigin({ origin: entry.origin, text: fenced(entry.text) });
	const call = entry.input === "" ? entry.name : `${entry.name} ${entry.input}`;
	if (entry.result === undefined) return handoffOpenCall({ call });
	return entry.result === "" ? handoffCall({ call }) : `${handoffCall({ call })}\n${fenced(entry.result)}`;
}

/** The first turn may hold no message. */
function handoffTurns(entries: readonly HandoffEntry[]): HandoffTurn[] {
	let turn: HandoffTurn = { asked: [], replied: [] };
	const turns = [turn];
	for (const entry of entries) {
		if (entry.kind === "message" && turn.replied.length > 0) {
			turn = { asked: [], replied: [] };
			turns.push(turn);
		}
		(entry.kind === "message" ? turn.asked : turn.replied).push(entryText(entry));
	}
	return turns;
}

export const paragraphs = (texts: readonly string[]): string => texts.join(GAP);

/** Each turn under its headings. */
export const turnTexts = (entries: readonly HandoffEntry[]): string[] =>
	handoffTurns(entries).flatMap(({ asked, replied }) => [
		...(asked.length > 0 ? [handoffUser({ text: paragraphs(asked) })] : []),
		...(replied.length > 0 ? [handoffAssistant({ text: paragraphs(replied) })] : []),
	]);

/** Changed files and dropped entries. */
export const handoffNotes = (handoff: Handoff): string[] => [
	...(handoff.files.length > 0 ? [handoffFiles({ files: handoff.files.map((file) => `- ${file}`).join("\n") })] : []),
	...(handoff.left > 0 ? [handoffLeft({ left: numberText(handoff.left) })] : []),
];

/** No line of it can be a tag. */
const oneLine = (text: string): string => text.replaceAll("\r", "\\r").replaceAll("\n", "\\n");

const frameText = ({ from }: Handoff): string => handoffFrame({ cli: oneLine(from.cli) });

const sourceText = ({ from }: Handoff): string[] =>
	from.path === undefined ? [] : [handoffSource({ path: oneLine(from.path) })];

export const seedTitle = ({ from }: Handoff): string => handoffTitle({ cli: oneLine(from.cli) });

/** The marked block, then what a later move keeps. */
const openingText = (handoff: Handoff): string =>
	paragraphs([
		`${OPENING_START}${frameText(handoff)}${OPENING_END}`,
		...(handoff.summary === undefined ? [] : [handoff.summary]),
		...handoffNotes(handoff),
		...sourceText(handoff),
	]);

/** An input that is no object is held under `input`. */
function seedInput(input: string): Record<string, unknown> {
	if (input === "") return {};
	const held = parseJson(input);
	const isObject = held !== null && typeof held === "object" && !Array.isArray(held);
	return isObject ? (held as Record<string, unknown>) : { input };
}

/** What a seeded session holds, opening first: each call with the answer that made it. It ends on an answer. */
export function seedTurns(handoff: Handoff): SeedTurn[] {
	const turns: SeedTurn[] = [{ kind: "opening", text: openingText(handoff) }];
	const answer = (text: string) => {
		const last = turns.at(-1);
		// Some providers refuse two in a row.
		if (last?.kind === "answer" && last.calls.length === 0) last.text = paragraphs([last.text, text]);
		else turns.push({ kind: "answer", text, calls: [] });
	};

	if (handoff.entries[0]?.kind !== "answer") answer(handoffReady);
	for (const entry of handoff.entries) {
		if (entry.kind === "answer") answer(entry.text);
		if (entry.kind === "message") turns.push({ kind: "message", text: entryText(entry) });
		if (entry.kind !== "call") continue;
		if (turns.at(-1)?.kind !== "answer") turns.push({ kind: "answer", text: "", calls: [] });
		const made = turns.at(-1) as Extract<SeedTurn, { kind: "answer" }>;
		const open = entry.result === undefined;
		made.calls.push({
			name: entry.name,
			input: seedInput(entry.input),
			result: entry.result ?? handoffOpenResult,
			failed: open || entry.failed === true,
			open,
		});
	}
	if (handoff.unfinished || turns.at(-1)?.kind !== "answer") answer(handoffUnfinished);
	return turns;
}

/** A past call as text, for a CLI whose session takes no call records. */
export function seedCallText({ name, input, result, open }: SeedCall): string {
	const call = Object.keys(input).length === 0 ? name : `${name} ${stringifyJson(input)}`;
	if (open) return handoffOpenCall({ call });
	return result === "" ? handoffCall({ call }) : `${handoffCall({ call })}\n${fenced(result)}`;
}

/** Markdown for a CLI that takes no seed. */
export function handoffText(handoff: Handoff): string {
	return paragraphs([
		frameText(handoff),
		...(handoff.summary === undefined ? [] : [handoffSummary({ summary: handoff.summary })]),
		...turnTexts(handoff.entries),
		handoffEnd,
		...handoffNotes(handoff),
		handoff.unfinished ? handoffUnfinished : handoffFinished,
		...sourceText(handoff),
	]);
}

/** A call's input as JSON text. */
export const wholeInput = (input: unknown): string => (typeof input === "string" ? input : stringifyJson(input ?? {}));
