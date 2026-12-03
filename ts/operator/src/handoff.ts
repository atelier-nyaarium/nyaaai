// Conversation handoffs, from any backend.

import { numberText } from "@nyaaai/contract/number";
import type { Handoff, HandoffEntry } from "@nyaaai/contract/shapes/handoff";
import { cutUtf8, utf8Length } from "@nyaaai/contract/text";
import {
	handoffAssistant,
	handoffCall,
	handoffEnd,
	handoffFiles,
	handoffFinished,
	handoffFrame,
	handoffLeft,
	handoffOpenCall,
	handoffOrigin,
	handoffSource,
	handoffSummary,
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
export interface HandoffTurn {
	asked: string[];
	replied: string[];
}

////////////////////////////////
//  Constants

export const HANDOFF_MAX_BYTES = 400_000;
const INPUT_BYTES = 500;
const RESULT_BYTES = 2000;

////////////////////////////////
//  Functions & Helpers

/** Copied: a slice keeps its whole text alive. */
const short = (text: string, maxBytes: number): string => {
	const cut = cutUtf8(text, maxBytes);
	return cut.length === text.length ? text : [...cut].join("");
};

export const shortInput = (text: string): string => short(text, INPUT_BYTES);

export const shortResult = (text: string): string => short(text, RESULT_BYTES);

const textBytes = (entry: HandoffEntry): number =>
	entry.kind === "call"
		? utf8Length(entry.name) + utf8Length(entry.input) + utf8Length(entry.result ?? "")
		: utf8Length(entry.text);

/** Takes short inputs and results; the last message and what follows it stay. */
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
export function handoffTurns(entries: readonly HandoffEntry[]): [HandoffTurn, ...HandoffTurn[]] {
	let turn: HandoffTurn = { asked: [], replied: [] };
	const turns: [HandoffTurn, ...HandoffTurn[]] = [turn];
	for (const entry of entries) {
		if (entry.kind === "message" && turn.replied.length > 0) {
			turn = { asked: [], replied: [] };
			turns.push(turn);
		}
		(entry.kind === "message" ? turn.asked : turn.replied).push(entryText(entry));
	}
	return turns;
}

export const paragraphs = (texts: readonly string[]): string => texts.join("\n\n");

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

/** Markdown for a CLI that takes no seed. */
export function handoffText(handoff: Handoff): string {
	return paragraphs([
		handoffFrame({ cli: handoff.from.cli }),
		...(handoff.summary === undefined ? [] : [handoffSummary({ summary: handoff.summary })]),
		...turnTexts(handoff.entries),
		handoffEnd,
		...handoffNotes(handoff),
		handoff.unfinished ? handoffUnfinished : handoffFinished,
		handoffSource({ path: handoff.from.path }),
	]);
}
