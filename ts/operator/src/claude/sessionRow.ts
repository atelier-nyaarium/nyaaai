// Claude Code session rows.

import { parseJson } from "@nyaaai/contract/json";

////////////////////////////////
//  Interfaces & Types

export type Row = Record<string, unknown>;

////////////////////////////////
//  Functions & Helpers

export const parseRow = (text: string): Row | null => {
	const row = parseJson(text);
	return row && typeof row === "object" && !Array.isArray(row) ? (row as Row) : null;
};

/** A session id names its file. */
export const isFileName = (id: string): boolean =>
	id !== "" && !id.includes("/") && !id.includes("\\") && id !== "." && id !== "..";

export const isBoundary = (row: Row) => row["type"] === "system" && row["subtype"] === "compact_boundary";

/** Plain text is one part. */
const partsIn = (content: unknown): Row[] => {
	if (typeof content === "string") return [{ type: "text", text: content }];
	return Array.isArray(content) ? (content.filter((part) => part && typeof part === "object") as Row[]) : [];
};

/** What a part without text says. */
export type Unsaid = (part: Row) => string;

const joinedText = (parts: Row[], unsaid: Unsaid = () => ""): string =>
	parts.map((part) => (typeof part["text"] === "string" ? part["text"] : unsaid(part))).join("\n");

export const partsOf = (row: Row): Row[] => partsIn((row["message"] as { content?: unknown } | undefined)?.content);

/** Excludes request-log duplicates. */
export const callPartsOf = (row: Row): { opened: Row[]; answered: Row[] } => {
	const held = (kind: string, key: string) =>
		partsOf(row).filter((part) => part["type"] === kind && typeof part[key] === "string");
	return {
		opened: row["type"] === "assistant" ? held("tool_use", "id") : [],
		answered: row["type"] === "user" ? held("tool_result", "tool_use_id") : [],
	};
};

export const callsOf = (row: Row): { opened: string[]; answered: string[] } => {
	const { opened, answered } = callPartsOf(row);
	return {
		opened: opened.map((part) => part["id"] as string),
		answered: answered.map((part) => part["tool_use_id"] as string),
	};
};

/** Text of a `tool_result` part. */
export const resultText = (part: Row, unsaid: Unsaid): string => joinedText(partsIn(part["content"]), unsaid);

/** What stands beside any tool results. */
export function besideResults(row: Row, unsaid: Unsaid): string | undefined {
	const parts = partsOf(row).filter((part) => part["type"] !== "tool_result");
	return parts.length === 0 ? undefined : joinedText(parts, unsaid);
}

export const textOf = (row: Row): string | undefined => {
	const parts = partsOf(row);
	return parts.length === 0 || parts.some((part) => part["type"] === "tool_result") ? undefined : joinedText(parts);
};

/** Queued prompt text. */
export function absorbedText(row: Row): string | undefined {
	if (row["type"] !== "attachment") return undefined;
	const held = row["attachment"] as Row | undefined;
	return held?.["type"] === "queued_command" && typeof held["prompt"] === "string" ? held["prompt"] : undefined;
}
