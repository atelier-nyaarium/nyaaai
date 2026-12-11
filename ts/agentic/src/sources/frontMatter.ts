// A skill file's front matter: the YAML subset skills use.

import type { FrontMatter, MatterValue } from "@nyaaai/contract/shapes/sources";

////////////////////////////////
//  Interfaces & Types

/** A scalar and where its line's content ended. */
type Quoted = { text: string; end: number };

////////////////////////////////
//  Constants & Init

const FENCE = "---";

////////////////////////////////
//  Functions & Helpers

const isSpace = (char: string | undefined): boolean => char === " " || char === "\t";

function indentOf(line: string): number {
	let at = 0;
	while (isSpace(line[at])) at += 1;
	return at;
}

function trimmed(text: string): string {
	let from = 0;
	let to = text.length;
	while (from < to && isSpace(text[from])) from += 1;
	while (to > from && isSpace(text[to - 1])) to -= 1;
	return text.slice(from, to);
}

const isBlank = (line: string): boolean => trimmed(line) === "";

const isComment = (line: string): boolean => line[indentOf(line)] === "#";

/** Up to a ` #` comment. */
function uncommented(text: string): string {
	for (let at = 0; at < text.length; at += 1) {
		if (text[at] === "#" && (at === 0 || isSpace(text[at - 1]))) return trimmed(text.slice(0, at));
	}
	return trimmed(text);
}

/** A quoted scalar that opens at `from` and closes on the same line. */
function quoted(text: string, from: number): Quoted | undefined {
	const mark = text[from];
	let out = "";
	let at = from + 1;
	while (at < text.length) {
		const char = text[at];
		if (mark === "'" && char === "'") {
			if (text[at + 1] !== "'") return { text: out, end: at + 1 };
			out += "'";
			at += 2;
		} else if (mark === '"' && char === '"') {
			return { text: out, end: at + 1 };
		} else if (mark === '"' && char === "\\") {
			const next = text[at + 1];
			if (next === "n") out += "\n";
			else if (next === "t") out += "\t";
			else if (next === '"' || next === "\\" || next === "/") out += next;
			else return undefined;
			at += 2;
		} else {
			out += char;
			at += 1;
		}
	}
	return undefined;
}

/** One scalar with nothing after it but a comment. */
function scalar(text: string): string | undefined {
	if (text[0] !== "'" && text[0] !== '"') return uncommented(text);
	const read = quoted(text, 0);
	if (read === undefined) return undefined;
	return uncommented(text.slice(read.end)) === "" ? read.text : undefined;
}

/** `[a, "b"]` on one line. */
function flowList(text: string): string[] | undefined {
	const inner = uncommented(text);
	if (inner[inner.length - 1] !== "]") return undefined;
	const items: string[] = [];
	let at = 1;
	const end = inner.length - 1;
	while (at < end) {
		while (at < end && isSpace(inner[at])) at += 1;
		if (at >= end) break;
		let item: string;
		if (inner[at] === "'" || inner[at] === '"') {
			const read = quoted(inner, at);
			if (read === undefined || read.end > end) return undefined;
			item = read.text;
			at = read.end;
			while (at < end && isSpace(inner[at])) at += 1;
		} else {
			const from = at;
			while (at < end && inner[at] !== ",") {
				if (inner[at] === "[" || inner[at] === "{") return undefined;
				at += 1;
			}
			item = trimmed(inner.slice(from, at));
		}
		if (at < end && inner[at] !== ",") return undefined;
		items.push(item);
		at += 1;
	}
	return items;
}

/** The lines under a key: blank ones and deeper ones. */
function under(lines: readonly string[], from: number): number {
	let at = from;
	let last = from;
	while (at < lines.length) {
		const line = lines[at] ?? "";
		if (isBlank(line)) {
			at += 1;
		} else if (indentOf(line) > 0) {
			at += 1;
			last = at;
		} else {
			break;
		}
	}
	return last;
}

/** A `|` or `>` block, less its trailing blank lines. */
function block(lines: readonly string[], folded: boolean): string {
	const first = lines.find((line) => !isBlank(line));
	if (first === undefined) return "";
	const indent = indentOf(first);
	const rows = lines.map((line) => (isBlank(line) ? "" : line.slice(Math.min(indent, indentOf(line)))));
	while (rows.length > 0 && rows[rows.length - 1] === "") rows.pop();
	if (!folded) return rows.join("\n");
	let out = "";
	let gap = false;
	for (const row of rows) {
		if (row === "") {
			out += "\n";
			gap = true;
		} else {
			out += out === "" || gap ? row : ` ${row}`;
			gap = false;
		}
	}
	return out;
}

/** `- item` lines. */
function blockList(lines: readonly string[]): string[] | undefined {
	const items: string[] = [];
	for (const line of lines) {
		if (isBlank(line) || isComment(line)) continue;
		const at = indentOf(line);
		if (line[at] !== "-" || (line.length > at + 1 && !isSpace(line[at + 1]))) return undefined;
		const item = scalar(trimmed(line.slice(at + 1)));
		if (item === undefined) return undefined;
		items.push(item);
	}
	return items;
}

/** A key's value from its own line's rest and the lines under it. Undefined: not readable. Null: a map, passed over. */
function keyValue(rest: string, below: readonly string[]): MatterValue | null | undefined {
	const first = below.find((line) => !isBlank(line) && !isComment(line));
	if (rest === "") {
		if (first === undefined) return "";
		return first[indentOf(first)] === "-" ? blockList(below) : null;
	}
	if (rest[0] === "|" || rest[0] === ">") {
		const style = uncommented(rest.slice(1));
		if (style !== "" && style !== "-" && style !== "+") return undefined;
		return block(below, rest[0] === ">");
	}
	if (rest[0] === "[") return first === undefined ? flowList(rest) : undefined;
	if (rest[0] === "{") {
		const inner = uncommented(rest);
		return first === undefined && inner[inner.length - 1] === "}" ? null : undefined;
	}
	if (rest[0] === "'" || rest[0] === '"') return first === undefined ? scalar(rest) : undefined;
	// A plain scalar runs on through deeper lines.
	let text = uncommented(rest);
	for (const line of below) {
		if (isBlank(line) || isComment(line)) continue;
		text += ` ${uncommented(line)}`;
	}
	return text;
}

/** Undefined: front matter this reader cannot place. A file with none is all body. */
export function frontMatter(source: string): FrontMatter | undefined {
	const text = source.charCodeAt(0) === 0xfeff ? source.slice(1) : source;
	const lines = text.split("\n").map((line) => (line[line.length - 1] === "\r" ? line.slice(0, -1) : line));
	if (trimmed(lines[0] ?? "") !== FENCE || isSpace((lines[0] ?? "")[0])) return { fields: {}, body: text };
	let close = 1;
	while (close < lines.length && trimmed(lines[close] ?? "") !== FENCE) close += 1;
	if (close >= lines.length || isSpace((lines[close] ?? "")[0])) return undefined;
	const head = lines.slice(1, close);
	// A key named twice keeps its last value.
	const fields = new Map<string, MatterValue>();
	let at = 0;
	while (at < head.length) {
		const line = head[at] ?? "";
		if (isBlank(line) || isComment(line)) {
			at += 1;
			continue;
		}
		if (indentOf(line) > 0) return undefined;
		let colon = 0;
		while (
			colon < line.length &&
			!(line[colon] === ":" && (colon + 1 === line.length || isSpace(line[colon + 1])))
		) {
			colon += 1;
		}
		const key = trimmed(line.slice(0, colon));
		if (colon >= line.length || key === "" || key[0] === "-" || key[0] === "'" || key[0] === '"') return undefined;
		const end = under(head, at + 1);
		const value = keyValue(trimmed(line.slice(colon + 1)), head.slice(at + 1, end));
		if (value === undefined) return undefined;
		if (value !== null) fields.set(key, value);
		at = Math.max(end, at + 1);
	}
	return { fields: Object.fromEntries(fields), body: lines.slice(close + 1).join("\n") };
}
