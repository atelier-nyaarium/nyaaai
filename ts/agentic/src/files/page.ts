import { numberText } from "@nyaaai/contract/number";
import { linesOf } from "./text";

////////////////////////////////
//  Interfaces & Types

/** Empty pages end at `from - 1`. */
export interface PageLines {
	from: number;
	to: number;
	of: number;
}

export interface Page {
	/** Numbered, tab-separated lines. */
	text: string;
	lines: PageLines;
}

////////////////////////////////
//  Constants

export const READ_LINES = 2000;

////////////////////////////////
//  Functions & Helpers

function pageOf(all: readonly string[], offset: number, count: number): Page {
	const shown = all.slice(offset - 1, offset - 1 + count);
	return {
		text: shown.map((line, at) => `${numberText(offset + at)}\t${line}`).join("\n"),
		lines: { from: offset, to: offset - 1 + shown.length, of: all.length },
	};
}

/** Empty files count as shown; past-end pages do not. */
export const shows = (page: Page): boolean => page.lines.to >= page.lines.from || page.lines.of === 0;

/** Read effect span. */
export const pageSpan = (file: string, { from, to, of }: PageLines) => ({
	file,
	from,
	to,
	whole: of === 0 || (from === 1 && to === of),
	...(to === of && of > 0 ? { end: true as const } : {}),
});

/** Offset is one-based. */
export const paged = (text: string, offset = 1, limit: number = READ_LINES): Page =>
	pageOf(linesOf(text), offset, limit);

/** Longest fitting page; preserves one line when available; requires monotone `fits`. */
export function fittedPage(text: string, offset: number, limit: number, fits: (page: Page) => boolean): Page {
	const all = linesOf(text);
	const whole = pageOf(all, offset, limit);
	const most = whole.lines.to - whole.lines.from + 1;
	if (most <= 1 || fits(whole)) return whole;
	// Low fits; high fails.
	let low = 1;
	let high = most;
	while (high - low > 1) {
		const middle = low + Math.floor((high - low) / 2);
		if (fits(pageOf(all, offset, middle))) low = middle;
		else high = middle;
	}
	return pageOf(all, offset, low);
}
