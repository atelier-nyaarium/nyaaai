// Locked write rules.

import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { utf8Length } from "@nyaaai/contract/text";
import { FILE_REFUSALS } from "./refusals";
import type { SeenRead, SeenView } from "./seen";
import { ABSENT, type Image, imageOf, MAX_FILE_BYTES, type Present, visibleHash } from "./text";

////////////////////////////////
//  Interfaces & Types

/** Resulting image and view. */
export type Ruled = { ok: true; image: Present; view: SeenView } | { ok: false; error: ToolFailure };

export interface EditAsk {
	file: string;
	oldText: string;
	newText: string;
	replaceAll?: boolean;
}

////////////////////////////////
//  Functions & Helpers

const lf = (text: string): string => text.replaceAll("\r\n", "\n");

/** Matches that do not overlap. */
const occurrences = (text: string, part: string): number => text.split(part).length - 1;

/** Requires current view; whole requires every line. */
function readOf(
	file: string,
	before: Image,
	seen: SeenRead,
	whole: boolean,
	scope: string | undefined,
): { ok: true; text: string } | { ok: false; error: ToolFailure } {
	if (!before.exists) return { ok: false, error: FILE_REFUSALS.missing(file) };
	if (!seen.current(file, before.text, scope)) {
		const error = seen.read(file, scope) ? FILE_REFUSALS.changedSinceRead(file) : FILE_REFUSALS.notRead(file);
		return { ok: false, error };
	}
	if (whole && !seen.whole(file, scope)) return { ok: false, error: FILE_REFUSALS.partialRead(file) };
	return { ok: true, text: before.text };
}

/** Writes preserve current views; full writes make them whole. */
const kept = (file: string, written: Present, seen: SeenRead, everyLine: boolean, scope?: string): SeenView => ({
	hash: visibleHash(written.text),
	whole: everyLine || seen.whole(file, scope),
});

/** No-read tool writes keep only a current prior view. */
export function viewAfter(
	file: string,
	before: Image,
	written: Image,
	seen: SeenRead,
	everyLine: boolean,
	scope?: string,
): SeenView | undefined {
	if (!before.exists || !written.exists || !seen.current(file, before.text, scope)) return undefined;
	return kept(file, written, seen, everyLine, scope);
}

/** Current whole view required. */
export function wholeWrite(
	ask: { file: string; text: string },
	before: Image,
	seen: SeenRead,
	maxBytes?: number,
	scope?: string,
): Ruled {
	const read = readOf(ask.file, before, seen, true, scope);
	if (!read.ok) return read;
	const made = imageOf(ask.file, ask.text, before, maxBytes);
	return made.ok ? { ...made, view: kept(ask.file, made.image, seen, true, scope) } : made;
}

/** Requires a current view; compares exact LF text. */
export function exactEdit(ask: EditAsk, before: Image, seen: SeenRead, maxBytes?: number, scope?: string): Ruled {
	const read = readOf(ask.file, before, seen, false, scope);
	if (!read.ok) return read;
	const text = lf(read.text);
	const [from, to] = [lf(ask.oldText), lf(ask.newText)];
	if (from === to) return { ok: false, error: FILE_REFUSALS.editNoChange(ask.file) };
	const count = occurrences(text, from);
	if (count === 0) return { ok: false, error: FILE_REFUSALS.editNotFound(ask.file) };
	if (count > 1 && ask.replaceAll !== true) return { ok: false, error: FILE_REFUSALS.editNotUnique(ask.file, count) };
	// Refuse huge results unbuilt. Near misses get `imageOf`'s exact size.
	const limit = maxBytes ?? MAX_FILE_BYTES;
	const grown = utf8Length(text) + count * (utf8Length(to) - utf8Length(from));
	if (grown > 2 * limit) return { ok: false, error: FILE_REFUSALS.textTooLarge(ask.file, grown, limit) };
	const made = imageOf(ask.file, text.split(from).join(to), before, maxBytes);
	return made.ok ? { ...made, view: kept(ask.file, made.image, seen, false, scope) } : made;
}

/** Current view required. */
export function removal(file: string, before: Image, seen: SeenRead, scope?: string): ToolFailure | undefined {
	const read = readOf(file, before, seen, false, scope);
	return read.ok ? undefined : read.error;
}

/** Absent path; resulting view is whole. */
export function creation(ask: { file: string; text: string }, maxBytes?: number): Ruled {
	const made = imageOf(ask.file, ask.text, ABSENT, maxBytes);
	return made.ok ? { ...made, view: { hash: visibleHash(made.image.text), whole: true } } : made;
}
