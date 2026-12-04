// Conversation handoffs, from any backend.

import { stringifyJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import type { Handoff, HandoffEntry } from "@nyaaai/contract/shapes/handoff";
import { cutUtf8, utf8Length } from "@nyaaai/contract/text";
import {
	handoffAssistant,
	handoffCall,
	handoffCalls,
	handoffEnd,
	handoffFiles,
	handoffFinished,
	handoffFrame,
	handoffLeft,
	handoffOpenCall,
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

/** An answer is the assistant's; the rest is the user's. */
export interface SeedMessage {
	kind: "opening" | "message" | "answer" | "calls";
	text: string;
}

/** Cleans one text. */
export type TextEdit = (text: string) => string;

////////////////////////////////
//  Constants

export const HANDOFF_MAX_BYTES = 400_000;
const INPUT_BYTES = 500;
const RESULT_BYTES = 2000;

export const GAP = "\n\n";
/** Tags no person types. */
export const OPENING_START = "<nyaaai-handoff>\n";
export const OPENING_END = "\n</nyaaai-handoff>";
export const CALLS_START = "<nyaaai-calls>\n";
export const CALLS_END = "\n</nyaaai-calls>";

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

type HandoffCall = Pick<Extract<HandoffEntry, { kind: "call" }>, "name" | "input" | "result">;

/** No result can close the tag. */
const callLine = ({ name, input, result }: HandoffCall): string =>
	stringifyJson({ name, input, ...(result === undefined ? {} : { result }) }).replaceAll("<", "\\u003c");

/** Calls that already ran, as one marked message in the user's role. */
const callsRecord = (calls: readonly HandoffCall[]): string =>
	`${CALLS_START}${[handoffCalls, ...calls.map(callLine)].join("\n")}${CALLS_END}`;

/** What a seeded session says, opening first; it ends on an answer. */
export function seedMessages(handoff: Handoff): SeedMessage[] {
	const messages: SeedMessage[] = [{ kind: "opening", text: openingText(handoff) }];
	const answer = (text: string) => {
		const last = messages.at(-1);
		// Some providers refuse two in a row.
		if (last?.kind === "answer") last.text = paragraphs([last.text, text]);
		else messages.push({ kind: "answer", text });
	};
	let calls: HandoffCall[] = [];
	const record = () => {
		if (calls.length === 0) return;
		messages.push({ kind: "calls", text: callsRecord(calls) });
		calls = [];
	};

	if (handoff.entries[0]?.kind !== "answer") answer(handoffReady);
	for (const entry of handoff.entries) {
		if (entry.kind === "call") {
			calls.push(entry);
			continue;
		}
		record();
		if (entry.kind === "answer") answer(entry.text);
		else messages.push({ kind: "message", text: entryText(entry) });
	}
	record();
	if (handoff.unfinished || messages.at(-1)?.kind !== "answer") answer(handoffUnfinished);
	return messages;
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
