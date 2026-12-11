// The sole builder of the reminder tag, and the guard for text that shares a message with one.

import { agentMode, remindersLeftOut } from "./prompts";
import type { AgentMode } from "./shapes/conversation";
import type { Reminder } from "./shapes/reminder";

////////////////////////////////
//  Interfaces & Types

declare const minted: unique symbol;

/** Only this module mints one, so other text cannot pass as a block. */
export type ReminderBlock = string & { readonly [minted]: true };

/** A model-bound message in one string. */
export interface ModelMessageParts {
	/** Attached file contents, sent as they are. */
	files?: string;
	reminders?: ReminderBlock | "";
	/** The person's words. */
	body?: string;
}

////////////////////////////////
//  Constants

export const REMINDER_TAG = "system-reminder";

/** Tag names only a program may open, in ASCII lowercase. */
const GUARDED_TAGS = ["system-reminder", "system_reminder", "channel"];

const ACT_LINE = "act: now";
const NEXT_LABEL = "next:";

/** Line starts the builder alone may write. */
const RESERVED_STARTS = ["act:", NEXT_LABEL];

////////////////////////////////
//  Functions & Helpers

/** ASCII only, so both languages agree. */
const isSpace = (unit: number) => unit === 0x20 || (unit >= 0x09 && unit <= 0x0d);

const isNameUnit = (unit: number) =>
	(unit >= 0x30 && unit <= 0x39) ||
	(unit >= 0x41 && unit <= 0x5a) ||
	(unit >= 0x61 && unit <= 0x7a) ||
	unit === 0x5f ||
	unit === 0x2d;

const lowered = (unit: number) => (unit >= 0x41 && unit <= 0x5a ? unit + 0x20 : unit);

/** ASCII case is ignored. `prefix` is lowercase. */
function hasPrefixAt(text: string, at: number, prefix: string): boolean {
	if (at + prefix.length > text.length) return false;
	for (let i = 0; i < prefix.length; i++) {
		if (lowered(text.charCodeAt(at + i)) !== prefix.charCodeAt(i)) return false;
	}
	return true;
}

function skipSpaces(text: string, at: number): number {
	let i = at;
	while (i < text.length && isSpace(text.charCodeAt(i))) i++;
	return i;
}

/** Whether a guarded tag's name follows the `<` before `at`, opening or closing. */
function guardedTagAt(text: string, at: number, tags: readonly string[]): boolean {
	let i = skipSpaces(text, at);
	if (text.charCodeAt(i) === 0x2f) i = skipSpaces(text, i + 1);
	return tags.some((word) => {
		if (!hasPrefixAt(text, i, word)) return false;
		const end = i + word.length;
		return end >= text.length || !isNameUnit(text.charCodeAt(end));
	});
}

/** Rewrites a forged tag's `<` so it reads as text, for the given tag names. */
export function neutralizeTags(text: string, tags: readonly string[]): string {
	let out = "";
	let from = 0;
	for (let at = text.indexOf("<"); at !== -1; at = text.indexOf("<", at + 1)) {
		if (!guardedTagAt(text, at + 1, tags)) continue;
		out += `${text.slice(from, at)}&lt;`;
		from = at + 1;
	}
	return from === 0 ? text : out + text.slice(from);
}

/** Rewrites a forged tag's `<` so it reads as text. For text that shares a message with a block. */
export function neutralizeMarkup(text: string): string {
	return neutralizeTags(text, GUARDED_TAGS);
}

/** One line: ASCII whitespace runs become one space, and the ends are trimmed. */
export function collapsedLine(text: string): string {
	let out = "";
	let gap = false;
	for (let at = 0; at < text.length; at++) {
		if (isSpace(text.charCodeAt(at))) {
			gap = out !== "";
			continue;
		}
		if (gap) out += " ";
		gap = false;
		out += text[at];
	}
	return out;
}

/** A data line cannot pass as the act or next line. */
function dataLine(line: string, verbatim: boolean): string {
	if (verbatim) {
		const kept = neutralizeMarkup(line);
		return RESERVED_STARTS.some((start) => hasPrefixAt(kept, 0, start)) ? `data: ${kept}` : kept;
	}
	const flat = neutralizeMarkup(collapsedLine(line));
	return RESERVED_STARTS.some((start) => hasPrefixAt(flat, 0, start)) ? `data: ${flat}` : flat;
}

/** Of items sharing a key, the last alone stays. */
export function newestByKey<T extends { key?: string }>(items: readonly T[]): T[] {
	const last = new Map<string, number>();
	items.forEach((item, at) => {
		if (item.key !== undefined) last.set(item.key, at);
	});
	return items.filter((item, at) => item.key === undefined || last.get(item.key) === at);
}

/** Empty without a data line. */
export function reminderBlock(reminder: Reminder): ReminderBlock | "" {
	const verbatim = reminder.verbatim === true;
	const made = reminder.lines.map((line) => dataLine(line, verbatim));
	const data = verbatim ? made : made.filter((line) => line !== "");
	if (data.length === 0) return "";
	const next = reminder.next === undefined ? "" : neutralizeMarkup(collapsedLine(reminder.next));
	const lines = [
		...(reminder.act === true ? [ACT_LINE] : []),
		...data,
		...(next === "" ? [] : [`${NEXT_LABEL} ${next}`]),
	];
	return `
<${REMINDER_TAG}>
${lines.join("\n")}
</${REMINDER_TAG}>
	`.trim() as ReminderBlock;
}

/** Plain reminders share one block. One that acts, names a call or is verbatim keeps its own, after it. */
export function reminderBlocks(reminders: readonly Reminder[]): ReminderBlock | "" {
	const kept = newestByKey(reminders);
	const pointed = (reminder: Reminder) =>
		reminder.act === true || reminder.next !== undefined || reminder.verbatim === true;
	const plain = reminderBlock({ lines: kept.filter((reminder) => !pointed(reminder)).flatMap(({ lines }) => lines) });
	const blocks = [plain, ...kept.filter(pointed).map(reminderBlock)].filter((block) => block !== "");
	return blocks.join("\n\n") as ReminderBlock | "";
}

/** A mode's name: ASCII letters, digits, `-` and `_`. */
export function isModeName(name: string): boolean {
	if (name === "") return false;
	for (let at = 0; at < name.length; at++) {
		if (!isNameUnit(name.charCodeAt(at))) return false;
	}
	return true;
}

/** A mode's notice. Empty without a line, or with a name that is not one. */
export function modeBlock(mode: AgentMode): ReminderBlock | "" {
	if (!isModeName(mode.name)) return "";
	const data = mode.lines.map((line) => dataLine(line, false)).filter((line) => line !== "");
	if (data.length === 0) return "";
	return `
<${REMINDER_TAG} Agent mode="${mode.name}">
${agentMode({ mode: mode.name })}
${data.join("\n")}
</${REMINDER_TAG}>
	`.trim() as ReminderBlock;
}

/** Whole reminders from the start within `cap`, then a count of the rest. No text is cut. */
export function cappedReminderBlocks(reminders: readonly Reminder[], cap: number): ReminderBlock | "" {
	const kept = newestByKey(reminders).filter((reminder) => reminderBlock(reminder) !== "");
	for (let shown = kept.length; shown >= 0; shown -= 1) {
		const left = kept.length - shown;
		const count = left === 0 ? [] : [{ lines: [remindersLeftOut({ count: String(left) })] }];
		const blocks = reminderBlocks([...kept.slice(0, shown), ...count]);
		if (blocks.length <= cap) return blocks;
	}
	return "";
}

/** Files, reminders, then the person's words. */
export function composeModelMessage(parts: ModelMessageParts): string {
	const body = parts.body ? neutralizeMarkup(parts.body) : "";
	return [parts.files ?? "", parts.reminders ?? "", body].filter((part) => part !== "").join("\n\n");
}
