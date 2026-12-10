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

export interface LineQuery {
	/** One-based. Absent: the last rows. */
	offset?: number;
	limit: number;
	find?: LineFind;
	/** UTF-16 units of a line `find` searches. */
	findCap?: number;
}

export interface LinePage {
	rows: Row[];
	/** Lines `find` matched from `offset` on. */
	matches?: number;
	scanIncomplete?: true;
}

export type ShownSpan = { from: number; to: number };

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

/** The rows a query picks. `text` starts at line `first`. */
export function pickedRows(text: string, first: number, query: LineQuery): LinePage {
	const { offset, limit, find, findCap } = query;
	const lines = linesOf(text);
	const start = offset === undefined ? 0 : Math.max(0, offset - first);
	if (find === undefined) {
		const from = offset === undefined ? Math.max(0, lines.length - limit) : start;
		const rows: Row[] = [];
		for (let at = from; at < lines.length && rows.length < limit; at++)
			rows.push({ number: first + at, text: cutLine(lines[at] as string, 0) });
		return { rows };
	}
	const hits: Row[] = [];
	let scanIncomplete = false;
	for (let at = start; at < lines.length; at++) {
		const line = lines[at] as string;
		const searched = findCap !== undefined && line.length > findCap ? sliceText(line, 0, findCap) : line;
		if (searched.length < line.length) scanIncomplete = true;
		const found = find(searched);
		if (found !== undefined) hits.push({ number: first + at, text: cutLine(line, found) });
	}
	const rows = offset === undefined ? hits.slice(Math.max(0, hits.length - limit)) : hits.slice(0, limit);
	return { rows, matches: hits.length, ...(scanIncomplete ? { scanIncomplete: true as const } : {}) };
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
