// What a model reads of a call's outcome.

import { stringifyJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { ToolAnswer } from "@nyaaai/contract/shapes/conversation";
import type { CallStatus } from "@nyaaai/contract/shapes/thread";
import type { ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import type { Issue } from "@nyaaai/contract/strictSchema";
import { refusalText, writtenBefore } from "../prompts";

////////////////////////////////
//  Interfaces & Types

export interface Rendered {
	text: string;
	isError: boolean;
	/** For a door that carries structured values. Absent beside a note or issues. */
	structured?: Record<string, unknown>;
}

////////////////////////////////
//  Functions & Helpers

/** One line an issue, its path first. */
export function issueLines(issues: readonly Issue[]): string[] {
	return issues.map((issue) => {
		const path = issue.path.map((part) => (typeof part === "number" ? numberText(part) : part)).join(".");
		return path === "" ? `${issue.message}.` : `${path}: ${issue.message}.`;
	});
}

export function failed(status: Exclude<CallStatus, "ok">, error: ToolFailure): ToolOutcome {
	return { status, error };
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** A string value is its own text; any other is JSON. */
const valueText = (value: unknown): string => (typeof value === "string" ? value : stringifyJson(value ?? null));

/** The value, or the failure with its fix and what it wrote first; then the issues; then the note. */
export function rendered(outcome: ToolOutcome): Rendered {
	const { status, value, error, effect, note, issues } = outcome;
	const isError = status !== "ok";
	const parts = [isError && error !== undefined ? refusalText(error) : valueText(value)];
	if (isError && effect?.kind === "written") parts.push(writtenBefore({ files: effect.files.join(", ") }));
	if (issues !== undefined && issues.length > 0) parts.push(issues.join("\n"));
	if (note !== undefined) parts.push(note);
	const text = parts.join("\n\n");
	if (isError || parts.length > 1) return { text, isError };
	return { text, isError, structured: isRecord(value) ? value : { output: value ?? null } };
}

/** The outcome as a run stores it. */
export function answerOf(outcome: ToolOutcome): ToolAnswer {
	const { status, effect, error, slots } = outcome;
	const { text, isError } = rendered(outcome);
	return {
		status,
		...(effect === undefined ? {} : { effect }),
		...(error === undefined ? {} : { error }),
		result: { text, isError },
		...(slots === undefined ? {} : { slots }),
	};
}
