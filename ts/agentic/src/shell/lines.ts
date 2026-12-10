// A job's output by line.

import { numberText } from "@nyaaai/contract/number";
import { sliceText } from "@nyaaai/contract/text";
import type { LineFind } from "../files/grep";
import { linesOf } from "../files/text";
import { shellLineCut } from "../prompts";

////////////////////////////////
//  Interfaces & Types

export interface Row {
	/** One-based, counted from the first line of output. */
	number: number;
	text: string;
}

export type ShownSpan = { from: number; to: number };

/** One window read from a cursor. */
export interface CursorRead {
	rows: Row[];
	/** The first line read. */
	start: number;
	/** The line after the last line read. */
	next: number;
	matches?: number;
	scanIncomplete?: true;
	/** Lines a `hide` finder took out. */
	hiddenLines: number[];
}

////////////////////////////////
//  Constants

/** UTF-16 units of a line shown. */
export const LINE_UNITS = 2000;

////////////////////////////////
//  Functions & Helpers

/** A long line keeps its start, or the part around `at`. Each cut end says what it left out. */
function cutLine(line: string, at: number): string {
	if (line.length <= LINE_UNITS) return line;
	const from = Math.max(0, Math.min(at - Math.floor(LINE_UNITS / 4), line.length - LINE_UNITS));
	const before = sliceText(line, 0, from).length;
	const shown = sliceText(line, from, from + LINE_UNITS);
	const mark = (count: number): string => (count > 0 ? shellLineCut({ count: numberText(count) }) : "");
	return `${mark(before)}${shown}${mark(line.length - before - shown.length)}`;
}

////////////////////////////////
//  Functions

/** One window from `start`; a finder hides the lines it misses, and `hide` lines a mute takes out. */
export function cursorRows(
	text: string,
	first: number,
	start: number,
	limit: number,
	find?: LineFind,
	findCap?: number,
	hide?: LineFind,
	hideCap?: number,
): CursorRead {
	const lines = linesOf(text);
	const from = Math.max(0, start - first);
	if (from >= lines.length)
		return { rows: [], start, next: start, hiddenLines: [], ...(find === undefined ? {} : { matches: 0 }) };
	const end = Math.min(lines.length, from + Math.max(limit, 1));
	const rows: Row[] = [];
	let matches = find === undefined ? undefined : 0;
	const hiddenLines: number[] = [];
	let scanIncomplete = false;
	for (let at = from; at < end; at++) {
		const line = lines[at] as string;
		if (hide !== undefined) {
			const searched = hideCap !== undefined && line.length > hideCap ? sliceText(line, 0, hideCap) : line;
			if (hide(searched) !== undefined) {
				hiddenLines.push(first + at);
				continue;
			}
		}
		const searched = findCap !== undefined && line.length > findCap ? sliceText(line, 0, findCap) : line;
		if (searched.length < line.length) scanIncomplete = true;
		const found = find?.(searched);
		if (find !== undefined && found === undefined) continue;
		rows.push({ number: first + at, text: cutLine(line, found ?? 0) });
		if (find !== undefined) matches = (matches ?? 0) + 1;
	}
	return {
		rows,
		start,
		next: first + end,
		hiddenLines,
		...(matches === undefined ? {} : { matches }),
		...(scanIncomplete ? { scanIncomplete: true as const } : {}),
	};
}

/** The most rows that fit, never under one: the last ones, or the first with `fromStart`. */
export function fittedRows(rows: readonly Row[], fromStart: boolean, fits: (rows: readonly Row[]) => boolean): Row[] {
	const kept = (count: number): Row[] => (fromStart ? rows.slice(0, count) : rows.slice(rows.length - count));
	if (rows.length <= 1 || fits(rows)) return [...rows];
	// Low fits; high fails.
	let low = 1;
	let high = rows.length;
	while (high - low > 1) {
		const middle = low + Math.floor((high - low) / 2);
		if (fits(kept(middle))) low = middle;
		else high = middle;
	}
	return kept(low);
}

/** First and last number shown. No rows: an empty span at `at`. */
export const shownSpan = (rows: readonly Row[], at: number): ShownSpan =>
	rows.length === 0
		? { from: at, to: at - 1 }
		: { from: (rows[0] as Row).number, to: (rows[rows.length - 1] as Row).number };

/** As a terminal shows them. */
export const plainText = (rows: readonly Row[]): string => rows.map((row) => row.text).join("\n");

/** Number, tab, line. */
export const numberedText = (rows: readonly Row[]): string =>
	rows.map((row) => `${numberText(row.number)}\t${row.text}`).join("\n");
