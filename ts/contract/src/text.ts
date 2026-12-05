// UTF-16 text helpers.

import { CCC, COMPOSE, DECOMP } from "./nfcTables";

////////////////////////////////
//  Functions & Helpers

const isHigh = (unit: number) => unit >= 0xd800 && unit <= 0xdbff;
const isLow = (unit: number) => unit >= 0xdc00 && unit <= 0xdfff;

const splits = (text: string, at: number) =>
	at > 0 && at < text.length && isHigh(text.charCodeAt(at - 1)) && isLow(text.charCodeAt(at));

const within = (text: string, at: number) => Math.min(text.length, Math.max(0, Math.trunc(at) || 0));

export const textLength = (text: string): number => text.length;

/** Clamps, then rounds down. */
export function cutBefore(text: string, at: number): number {
	const held = within(text, at);
	return splits(text, held) ? held - 1 : held;
}

/** Clamps, then rounds up. */
export function cutAfter(text: string, at: number): number {
	const held = within(text, at);
	return splits(text, held) ? held + 1 : held;
}

export const headOf = (text: string, max: number): string => text.slice(0, cutBefore(text, max));

export const tailOf = (text: string, max: number): string =>
	text.slice(cutAfter(text, text.length - within(text, max)));

/** Bounds avoid pair splits. */
export function sliceText(text: string, start: number, end: number = text.length): string {
	const from = cutBefore(text, start);
	return text.slice(from, Math.max(from, cutBefore(text, end)));
}

export const indexOfText = (text: string, needle: string, from = 0): number => text.indexOf(needle, within(text, from));

export const lastIndexOfText = (text: string, needle: string, from: number = text.length): number =>
	text.lastIndexOf(needle, within(text, from));

const UTF8 = new TextEncoder();

export const utf8Length = (text: string): number => UTF8.encode(text).length;

/** Encodes lone surrogates as U+FFFD. */
export const utf8Bytes = (text: string): Uint8Array => UTF8.encode(text);

/** Strict UTF-8; drops BOM, returns undefined on invalid bytes. */
export function strictUtf8(bytes: Uint8Array): string | undefined {
	try {
		return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
	} catch {
		return undefined;
	}
}

export function hasLoneSurrogate(text: string): boolean {
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		if (isLow(unit)) return true;
		if (!isHigh(unit)) continue;
		if (at + 1 >= text.length || !isLow(text.charCodeAt(at + 1))) return true;
		at += 1;
	}
	return false;
}

/** Preserves UTF-8 boundaries. */
export function cutUtf8(text: string, maxBytes: number): string {
	let bytes = 0;
	let end = 0;
	for (const char of text) {
		bytes += utf8Length(char);
		if (bytes > maxBytes) break;
		end += char.length;
	}
	return text.slice(0, end);
}

function mapAscii(text: string, from: number, to: number, shift: number): string {
	let out = "";
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		out += unit >= from && unit <= to ? String.fromCharCode(unit + shift) : text[at];
	}
	return out;
}

export const asciiLower = (text: string): string => mapAscii(text, 0x41, 0x5a, 0x20);

export const asciiUpper = (text: string): string => mapAscii(text, 0x61, 0x7a, -0x20);

/** ECMAScript whitespace. */
export function isSpace(unit: number): boolean {
	return (
		(unit >= 0x09 && unit <= 0x0d) ||
		unit === 0x20 ||
		unit === 0xa0 ||
		unit === 0x1680 ||
		(unit >= 0x2000 && unit <= 0x200a) ||
		unit === 0x2028 ||
		unit === 0x2029 ||
		unit === 0x202f ||
		unit === 0x205f ||
		unit === 0x3000 ||
		unit === 0xfeff
	);
}

/** Trims ECMAScript whitespace. */
export function trimText(text: string): string {
	let start = 0;
	let end = text.length;
	while (start < end && isSpace(text.charCodeAt(start))) start += 1;
	while (end > start && isSpace(text.charCodeAt(end - 1))) end -= 1;
	return text.slice(start, end);
}

/** Collapses whitespace runs to spaces. */
export function collapseSpace(text: string): string {
	const words: string[] = [];
	let from = -1;
	for (let at = 0; at <= text.length; at++) {
		if (at === text.length || isSpace(text.charCodeAt(at))) {
			if (from >= 0) words.push(text.slice(from, at));
			from = -1;
		} else if (from < 0) {
			from = at;
		}
	}
	return words.join(" ");
}

////////////////////////////////
//  NFC normalization

const S_BASE = 0xac00;
const L_BASE = 0x1100;
const V_BASE = 0x1161;
const T_BASE = 0x11a7;
const L_COUNT = 19;
const V_COUNT = 21;
const T_COUNT = 28;
const N_COUNT = V_COUNT * T_COUNT;
const S_COUNT = L_COUNT * N_COUNT;

const cccOf = (cp: number): number => {
	let lo = 0;
	let hi = CCC.length;
	while (lo < hi) {
		const mid = (lo + hi) >>> 1;
		if (CCC[mid]! >>> 8 < cp) lo = mid + 1;
		else hi = mid;
	}
	return lo < CCC.length && CCC[lo]! >>> 8 === cp ? CCC[lo]! & 0xff : 0;
};

const decompOf = (cp: number): number[] | undefined => {
	let lo = 0;
	let hi = DECOMP.length / 3;
	while (lo < hi) {
		const mid = (lo + hi) >>> 1;
		if (DECOMP[mid * 3]! < cp) lo = mid + 1;
		else hi = mid;
	}
	if (lo >= DECOMP.length / 3 || DECOMP[lo * 3]! !== cp) return undefined;
	const second = DECOMP[lo * 3 + 2]!;
	return second === 0 ? [DECOMP[lo * 3 + 1]!] : [DECOMP[lo * 3 + 1]!, second];
};

const composeOf = (first: number, second: number): number | undefined => {
	let lo = 0;
	let hi = COMPOSE.length / 3;
	while (lo < hi) {
		const mid = (lo + hi) >>> 1;
		const held = COMPOSE[mid * 3]!;
		if (held < first || (held === first && COMPOSE[mid * 3 + 1]! < second)) lo = mid + 1;
		else hi = mid;
	}
	if (lo >= COMPOSE.length / 3) return undefined;
	const held = COMPOSE[lo * 3]!;
	return held === first && COMPOSE[lo * 3 + 1]! === second ? COMPOSE[lo * 3 + 2]! : undefined;
};

const appendDecomposed = (cp: number, out: number[]): void => {
	if (cp >= S_BASE && cp < S_BASE + S_COUNT) {
		const index = cp - S_BASE;
		out.push(L_BASE + Math.floor(index / N_COUNT), V_BASE + Math.floor((index % N_COUNT) / T_COUNT));
		const tail = T_BASE + (index % T_COUNT);
		if (tail !== T_BASE) out.push(tail);
		return;
	}
	const parts = decompOf(cp);
	if (parts === undefined) {
		out.push(cp);
		return;
	}
	for (const part of parts) appendDecomposed(part, out);
};

const isAscii = (text: string): boolean => {
	for (let at = 0; at < text.length; at++) if (text.charCodeAt(at) >= 0x80) return false;
	return true;
};

const SLOW = 255;
let quick: Uint8Array | undefined;

/** Per code point: its class if Yes, SLOW if No or Maybe; derived once from the tables. */
const quickTable = (): Uint8Array => {
	if (quick !== undefined) return quick;
	let top = 0;
	for (const packed of CCC) top = Math.max(top, packed >>> 8);
	for (let at = 0; at < DECOMP.length; at += 3) top = Math.max(top, DECOMP[at]!);
	for (let at = 0; at < COMPOSE.length; at += 3) top = Math.max(top, COMPOSE[at + 1]!);
	const table = new Uint8Array(top + 1);
	for (const packed of CCC) table[packed >>> 8] = packed & 0xff;
	for (let at = 0; at < DECOMP.length; at += 3) {
		const cp = DECOMP[at]!;
		const second = DECOMP[at + 2]!;
		if (second === 0 || composeOf(DECOMP[at + 1]!, second) !== cp) table[cp] = SLOW;
	}
	for (let at = 0; at < COMPOSE.length; at += 3) table[COMPOSE[at + 1]!] = SLOW;
	for (let cp = V_BASE; cp < V_BASE + V_COUNT; cp++) table[cp] = SLOW;
	for (let cp = T_BASE + 1; cp < T_BASE + T_COUNT; cp++) table[cp] = SLOW;
	quick = table;
	return table;
};

/** UAX #15 quick check: true only for a text that is already NFC. */
const isNormal = (text: string): boolean => {
	const table = quickTable();
	let last = 0;
	for (let at = 0; at < text.length; at++) {
		let cp = text.charCodeAt(at);
		if (cp < 0x300) {
			last = 0;
			continue;
		}
		if (cp >= 0xd800 && cp <= 0xdfff) {
			const next = text.charCodeAt(at + 1);
			if (cp > 0xdbff || !(next >= 0xdc00 && next <= 0xdfff)) return false;
			cp = 0x10000 + ((cp - 0xd800) << 10) + (next - 0xdc00);
			at += 1;
		}
		const held = cp < table.length ? table[cp]! : 0;
		if (held === 0) {
			last = 0;
			continue;
		}
		if (held === SLOW || held < last) return false;
		last = held;
	}
	return true;
};

/** Unicode 17.0 NFC; a text already in NFC comes back as it is. */
export function nfc(text: string): string {
	if (isAscii(text) || isNormal(text)) return text;
	const codes: number[] = [];
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		if (unit >= 0xd800 && unit <= 0xdbff) {
			const next = text.charCodeAt(at + 1);
			if (at + 1 < text.length && next >= 0xdc00 && next <= 0xdfff) {
				codes.push(0x10000 + (unit - 0xd800) * 0x400 + (next - 0xdc00));
				at += 1;
			} else {
				codes.push(0xfffd);
			}
		} else if (unit >= 0xdc00 && unit <= 0xdfff) {
			codes.push(0xfffd);
		} else {
			codes.push(unit);
		}
	}
	const decomposed: number[] = [];
	for (const cp of codes) appendDecomposed(cp, decomposed);
	let at = 0;
	while (at < decomposed.length) {
		if (cccOf(decomposed[at]!) === 0) {
			at += 1;
			continue;
		}
		let end = at;
		while (end < decomposed.length && cccOf(decomposed[end]!) !== 0) end += 1;
		const run = decomposed.slice(at, end).map((cp) => [cp, cccOf(cp)] as [number, number]);
		run.sort((left, right) => left[1] - right[1]);
		for (let cursor = 0; cursor < run.length; cursor++) decomposed[at + cursor] = run[cursor]![0];
		at = end;
	}
	const composed: number[] = [decomposed[0]!];
	let starter = 0;
	let lastClass = -1;
	for (let cursor = 1; cursor < decomposed.length; cursor++) {
		const cp = decomposed[cursor]!;
		const previous = composed[composed.length - 1]!;
		if (previous >= L_BASE && previous < L_BASE + L_COUNT && cp >= V_BASE && cp < V_BASE + V_COUNT) {
			composed[composed.length - 1] = S_BASE + (previous - L_BASE) * N_COUNT + (cp - V_BASE) * T_COUNT;
			starter = composed.length - 1;
			lastClass = -1;
			continue;
		}
		if (
			previous >= S_BASE &&
			previous < S_BASE + S_COUNT &&
			(previous - S_BASE) % T_COUNT === 0 &&
			cp > T_BASE &&
			cp < T_BASE + T_COUNT
		) {
			composed[composed.length - 1] = previous + (cp - T_BASE);
			starter = composed.length - 1;
			lastClass = -1;
			continue;
		}
		const class_ = cccOf(cp);
		if (lastClass < class_) {
			const pair = composeOf(composed[starter]!, cp);
			if (pair !== undefined) {
				composed[starter] = pair;
				continue;
			}
		}
		composed.push(cp);
		if (class_ === 0) {
			starter = composed.length - 1;
			lastClass = -1;
		} else {
			lastClass = class_;
		}
	}
	return composed.map((cp) => String.fromCodePoint(cp)).join("");
}

const fromPoint = (point: number): string =>
	point < 0x10000
		? String.fromCharCode(point)
		: String.fromCharCode(0xd800 + ((point - 0x10000) >> 10), 0xdc00 + ((point - 0x10000) & 0x3ff));

/** WHATWG UTF-8 decoding of chunks. */
export class Utf8Decoder {
	private point = 0;
	private needed = 0;
	private seen = 0;
	private lower = 0x80;
	private upper = 0xbf;
	private started = false;

	/** Holds an incomplete sequence for the next chunk. */
	push(bytes: Uint8Array): string {
		let out = "";
		for (let at = 0; at < bytes.length; at++) {
			const byte = bytes[at] as number;
			if (this.needed === 0) {
				out += this.lead(byte);
				continue;
			}
			if (byte < this.lower || byte > this.upper) {
				this.reset();
				out += this.emit(0xfffd);
				at -= 1;
				continue;
			}
			this.lower = 0x80;
			this.upper = 0xbf;
			this.point = (this.point << 6) | (byte & 0x3f);
			this.seen += 1;
			if (this.seen === this.needed) {
				const point = this.point;
				this.reset();
				out += this.emit(point);
			}
		}
		return out;
	}

	/** Turns a held sequence into U+FFFD; the decoder starts over. */
	end(): string {
		const out = this.needed === 0 ? "" : this.emit(0xfffd);
		this.reset();
		this.started = false;
		return out;
	}

	private lead(byte: number): string {
		if (byte < 0x80) return this.emit(byte);
		if (byte >= 0xc2 && byte <= 0xdf) {
			this.needed = 1;
			this.point = byte & 0x1f;
		} else if (byte >= 0xe0 && byte <= 0xef) {
			if (byte === 0xe0) this.lower = 0xa0;
			if (byte === 0xed) this.upper = 0x9f;
			this.needed = 2;
			this.point = byte & 0xf;
		} else if (byte >= 0xf0 && byte <= 0xf4) {
			if (byte === 0xf0) this.lower = 0x90;
			if (byte === 0xf4) this.upper = 0x8f;
			this.needed = 3;
			this.point = byte & 7;
		} else {
			return this.emit(0xfffd);
		}
		return "";
	}

	/** Drops a byte order mark that starts the stream. */
	private emit(point: number): string {
		const first = !this.started;
		this.started = true;
		return first && point === 0xfeff ? "" : fromPoint(point);
	}

	private reset(): void {
		this.point = 0;
		this.needed = 0;
		this.seen = 0;
		this.lower = 0x80;
		this.upper = 0xbf;
	}
}

/** A character of category Cc: C0, DEL or C1. */
export function hasControl(text: string): boolean {
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		if (unit < 0x20 || (unit >= 0x7f && unit <= 0x9f)) return true;
	}
	return false;
}

const SEGMENT_KEPT = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_.!~*'()";
const HEX = "0123456789ABCDEF";

/** Percent-encodes as `encodeURIComponent` does. */
export function encodePathSegment(text: string): string {
	let out = "";
	for (let at = 0; at < text.length; at++) {
		let point = text.charCodeAt(at);
		if (isHigh(point) && at + 1 < text.length && isLow(text.charCodeAt(at + 1))) {
			point = 0x10000 + ((point - 0xd800) << 10) + (text.charCodeAt(at + 1) - 0xdc00);
			at += 1;
		} else if (isHigh(point) || isLow(point)) {
			point = 0xfffd;
		}
		if (point < 0x80 && SEGMENT_KEPT.includes(String.fromCharCode(point))) {
			out += String.fromCharCode(point);
			continue;
		}
		const bytes =
			point < 0x80
				? [point]
				: point < 0x800
					? [0xc0 | (point >> 6), 0x80 | (point & 0x3f)]
					: point < 0x10000
						? [0xe0 | (point >> 12), 0x80 | ((point >> 6) & 0x3f), 0x80 | (point & 0x3f)]
						: [
								0xf0 | (point >> 18),
								0x80 | ((point >> 12) & 0x3f),
								0x80 | ((point >> 6) & 0x3f),
								0x80 | (point & 0x3f),
							];
		for (const byte of bytes) out += `%${HEX[byte >> 4]}${HEX[byte & 15]}`;
	}
	return out;
}
