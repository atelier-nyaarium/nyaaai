// File text images.

import { sha256Hex } from "@nyaaai/contract/sha256";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { hasLoneSurrogate, strictUtf8, utf8Bytes, utf8Length } from "@nyaaai/contract/text";
import { FILE_REFUSALS } from "./refusals";

////////////////////////////////
//  Interfaces & Types

export type LineEnding = "\n" | "\r\n";

/** Text omits BOM; hash includes it. */
export interface Present {
	exists: true;
	text: string;
	hash: string;
	bom: boolean;
	eol: LineEnding | null;
}

export type Image = { exists: false } | Present;

export type Imaged = { ok: true; image: Image } | { ok: false; error: ToolFailure };

export type Made = { ok: true; image: Present } | { ok: false; error: ToolFailure };

export type Read = { ok: true; text: string; bom: boolean } | { ok: false; error: ToolFailure };

////////////////////////////////
//  Constants

const BYTE_ORDER_MARK = String.fromCharCode(0xfeff);

const BOM_BYTES = 3;

/** 128-bit hash prefix. */
const HASH_LENGTH = 32;

const CR = 0x0d;
const LF = 0x0a;

export const ABSENT: Image = { exists: false };

/** Default file cap. */
export const MAX_FILE_BYTES = 4 * 1024 * 1024;

////////////////////////////////
//  Functions & Helpers

/** Mixed: any lone CR or CRLF beside LF. */
export function lineEndingOf(text: string): LineEnding | null | "mixed" {
	let crlf = false;
	let lf = false;
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		if (unit === LF) lf = true;
		if (unit !== CR) continue;
		if (text.charCodeAt(at + 1) !== LF) return "mixed";
		crlf = true;
		at += 1;
	}
	if (crlf && lf) return "mixed";
	return crlf ? "\r\n" : lf ? "\n" : null;
}

/** Normalizes CR, LF, CRLF. */
export function withEnding(text: string, ending: LineEnding | null): string {
	if (ending === null) return text;
	let out = "";
	let from = 0;
	for (let at = 0; at < text.length; at++) {
		const unit = text.charCodeAt(at);
		if (unit !== CR && unit !== LF) continue;
		out += text.slice(from, at) + ending;
		if (unit === CR && text.charCodeAt(at + 1) === LF) at += 1;
		from = at + 1;
	}
	return from === 0 ? text : out + text.slice(from);
}

/** Empty text has no lines; final newline adds none. */
export function linesOf(text: string): string[] {
	const lines: string[] = [];
	let from = 0;
	for (let at = 0; at < text.length; at++) {
		if (text.charCodeAt(at) !== LF) continue;
		lines.push(text.slice(from, at > from && text.charCodeAt(at - 1) === CR ? at - 1 : at));
		from = at + 1;
	}
	if (from < text.length) lines.push(text.slice(from));
	return lines;
}

const hashed = (text: string): string => sha256Hex(utf8Bytes(text)).slice(0, HASH_LENGTH);

export const contentHash = (text: string, bom: boolean): string => hashed(bom ? BYTE_ORDER_MARK + text : text);

/** BOM and CRLF ignored. */
export function visibleHash(text: string): string {
	const bare = text.startsWith(BYTE_ORDER_MARK) ? text.slice(1) : text;
	return hashed(bare.replaceAll("\r\n", "\n"));
}

function image(file: string, text: string, bom: boolean): Made {
	const eol = lineEndingOf(text);
	if (eol === "mixed") return { ok: false, error: FILE_REFUSALS.mixedEndings(file) };
	return { ok: true, image: { exists: true, text, hash: contentHash(text, bom), bom, eol } };
}

/** Strict UTF-8; drops BOM, rejects nulls, accepts any endings, caps bytes. */
export function readable(file: string, bytes: Uint8Array, maxBytes: number = MAX_FILE_BYTES): Read {
	if (bytes.length > maxBytes) return { ok: false, error: FILE_REFUSALS.tooLarge(file, bytes.length, maxBytes) };
	if (bytes.includes(0)) return { ok: false, error: FILE_REFUSALS.binary(file) };
	const text = strictUtf8(bytes);
	if (text === undefined) return { ok: false, error: FILE_REFUSALS.notUtf8(file) };
	return { ok: true, text, bom: bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf };
}

/** Missing bytes mean absent; mixed endings refuse. */
export function decode(file: string, bytes: Uint8Array | null, maxBytes: number = MAX_FILE_BYTES): Imaged {
	if (bytes === null) return { ok: true, image: ABSENT };
	const read = readable(file, bytes, maxBytes);
	return read.ok ? image(file, read.text, read.bom) : read;
}

/** Uses existing endings; absent files keep text. */
export const reshape = (text: string, like: Image): string => (like.exists ? withEnding(text, like.eol) : text);

/** Preserves endings and BOM. */
export function imageOf(file: string, text: string, like: Image, maxBytes: number = MAX_FILE_BYTES): Made {
	const shaped = reshape(text, like);
	const bom = like.exists && like.bom;
	if (shaped.includes("\0")) return { ok: false, error: FILE_REFUSALS.nullCharacter(file) };
	if (hasLoneSurrogate(shaped)) return { ok: false, error: FILE_REFUSALS.unpairedSurrogates(file) };
	const bytes = utf8Length(shaped) + (bom ? BOM_BYTES : 0);
	if (bytes > maxBytes) return { ok: false, error: FILE_REFUSALS.textTooLarge(file, bytes, maxBytes) };
	return image(file, shaped, bom);
}

export const encode = (image: Present): Uint8Array => utf8Bytes(image.bom ? BYTE_ORDER_MARK + image.text : image.text);
