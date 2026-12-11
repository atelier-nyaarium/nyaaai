import { Pattern, PatternError } from "@nyaaai/contract/pattern";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { headOf, sliceText, strictUtf8 } from "@nyaaai/contract/text";
import { type Scheduler, systemScheduler } from "@nyaaai/contract/time";
import type { Folder } from "@nyaaai/process/folder";
import { FILE_REFUSALS } from "./refusals";
import { linesOf, MAX_FILE_BYTES } from "./text";

////////////////////////////////
//  Interfaces & Types

/** One-based line, UTF-16 column. */
export type GrepHit = {
	file: string;
	line: number;
	column: number;
	/** Line or matched excerpt. */
	text: string;
};

/** `truncated` means more hits; `scanIncomplete` means skipped text. */
export type GrepAnswer = {
	matches: GrepHit[];
	truncated?: true;
	scanIncomplete?: true;
};

/** Zero-based UTF-16 match offset. */
export type LineFind = (line: string) => number | undefined;

/** Per-line UTF-16 cap. */
export type Finder = { ok: true; find: LineFind; lineCap?: number } | { ok: false; error: ToolFailure };

export interface GrepPorts {
	folder: Pick<Folder, "read">;
	/** Oversized files skip. */
	maxBytes?: number;
	/** Total read cap. */
	maxReadBytes?: number;
	/** Search time cap. */
	maxMs?: number;
	/** System scheduler default. */
	scheduler?: Pick<Scheduler, "nowMs" | "sleep">;
}

export interface GrepScan {
	/** Real root-relative paths, searched in order. */
	files: readonly string[];
	/** False after partial listing. */
	complete: boolean;
	finder: Extract<Finder, { ok: true }>;
	/** Clamped to `GREP_MAX_LIMIT`. */
	limit?: number;
}

////////////////////////////////
//  Constants

export const GREP_LIMIT = 50;

export const GREP_MAX_LIMIT = 200;

/** UTF-16 display cap. */
export const GREP_LINE = 300;

/** UTF-16 context before match. */
const GREP_LEAD = 100;

/** Per-line UTF-16 cap. */
export const GREP_PATTERN_LINE = 10_000;

export const GREP_READ_BYTES = 64 * 1024 * 1024;

export const GREP_MS = 10_000;

/** Yield interval. */
const SLICE_MS = 20;

/** Clock-check interval. */
const SLICE_LINES = 64;

const SLASH = "/";

////////////////////////////////
//  Functions & Helpers

/** Slash form needs `ims` flags, each once, and a non-empty source; otherwise whole input is the source. */
function regexParts(pattern: string): { source: string; flags: string } {
	const close = pattern.lastIndexOf(SLASH);
	if (!pattern.startsWith(SLASH) || close <= 0) return { source: pattern, flags: "" };
	const source = pattern.slice(1, close);
	if (source === "") return { source: pattern, flags: "" };
	const flags = pattern.slice(close + 1);
	let seen = "";
	for (let at = 0; at < flags.length; at++) {
		const flag = flags[at] as string;
		if (flag !== "i" && flag !== "m" && flag !== "s") return { source: pattern, flags: "" };
		if (seen.includes(flag)) return { source: pattern, flags: "" };
		seen += flag;
	}
	return { source, flags };
}

/** Regex, bare or `/source/flags`; a bare literal searches the whole line. */
export function lineFinder(pattern: string): Finder {
	const { source, flags } = regexParts(pattern);
	try {
		const compiled = Pattern.compile(source, flags);
		const literal = source === pattern ? compiled.literal() : undefined;
		if (literal !== undefined) {
			return {
				ok: true,
				find: (line) => {
					const at = line.indexOf(literal);
					return at < 0 ? undefined : at;
				},
			};
		}
		return { ok: true, find: (line) => compiled.find(line)?.start, lineCap: GREP_PATTERN_LINE };
	} catch (error) {
		if (!(error instanceof PatternError)) throw error;
		return { ok: false, error: FILE_REFUSALS.badPattern(error.message) };
	}
}

/** Long-line excerpts center around matches. */
function shown(line: string, at: number): string {
	if (line.length <= GREP_LINE) return line;
	const from = Math.max(0, Math.min(at - GREP_LEAD, line.length - GREP_LINE));
	return sliceText(line, from, from + GREP_LINE);
}

/** Ordered, first-hit-per-line search; skips oversized or unreadable files; yields at `SLICE_MS`; caller drops canceled results. */
export async function grep(ports: GrepPorts, scan: GrepScan, signal: AbortSignal): Promise<GrepAnswer> {
	const maxBytes = ports.maxBytes ?? MAX_FILE_BYTES;
	const maxRead = ports.maxReadBytes ?? GREP_READ_BYTES;
	const clock = ports.scheduler ?? systemScheduler;
	const limit = Math.max(1, Math.min(scan.limit ?? GREP_LIMIT, GREP_MAX_LIMIT));
	const { find, lineCap } = scan.finder;
	const matches: GrepHit[] = [];
	const endsMs = clock.nowMs() + (ports.maxMs ?? GREP_MS);
	let turnMs = clock.nowMs();
	let complete = scan.complete;
	let late = false;
	let read = 0;
	const goesOn = async (): Promise<boolean> => {
		const now = clock.nowMs();
		if (now >= endsMs) late = true;
		else if (now - turnMs >= SLICE_MS) {
			await clock.sleep(0);
			turnMs = clock.nowMs();
		}
		return !late && !signal.aborted;
	};
	/** Extra hit marks truncation. */
	const searched = async (file: string, text: string): Promise<boolean> => {
		for (const [index, line] of linesOf(text).entries()) {
			if (matches.length > limit) return false;
			if (index % SLICE_LINES === SLICE_LINES - 1 && !(await goesOn())) return false;
			const head = lineCap !== undefined && line.length > lineCap ? headOf(line, lineCap) : line;
			if (head.length < line.length) complete = false;
			const at = find(head);
			if (at !== undefined) matches.push({ file, line: index + 1, column: at + 1, text: shown(line, at) });
		}
		return true;
	};
	for (const file of scan.files) {
		if (matches.length > limit || !(await goesOn())) break;
		const held = await ports.folder.read(file, Math.min(maxBytes, maxRead - read));
		if (!held.ok) {
			if (held.why !== "tooLarge" || held.bytes > maxBytes) continue;
			// Read-budget refusal, not file cap.
			complete = false;
			break;
		}
		read += held.bytes.length;
		if (held.bytes.includes(0)) continue;
		const text = strictUtf8(held.bytes);
		if (text !== undefined && !(await searched(file, text))) break;
	}
	if (late) complete = false;
	const truncated = matches.length > limit;
	return {
		matches: truncated ? matches.slice(0, limit) : matches,
		...(truncated ? { truncated: true as const } : {}),
		...(complete ? {} : { scanIncomplete: true as const }),
	};
}
