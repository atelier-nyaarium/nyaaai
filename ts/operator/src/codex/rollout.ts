// What a Codex rollout file holds that its app server does not list.

import { parseJson } from "@nyaaai/contract/json";
import { rowOf, rowsOf, textAt } from "../handoffReader";

////////////////////////////////
//  Interfaces & Types

/** A message the model sees, by the line it is on. */
export interface CodexMessage {
	at: number;
	/** The turn it names; an injected one names no turn of the thread. */
	turn: string;
	role: "user" | "assistant";
	text: string;
}

export interface CodexRollout {
	messages: CodexMessage[];
	/** The line each turn starts on. */
	turns: Map<string, number>;
}

////////////////////////////////
//  Constants

/** Only a line with one of these is parsed. */
const MESSAGE_MARK = '"retained_source"';
const TURN_MARK = '"task_started"';

////////////////////////////////
//  Functions & Helpers

function messageOf(payload: unknown, source: unknown, at: number): CodexMessage[] {
	const [role, turn] = [textAt(payload, "role"), textAt(rowOf(source)?.["id"], "turn_id")];
	if (rowOf(payload)?.["type"] !== "message" || turn === undefined) return [];
	if (role !== "user" && role !== "assistant") return [];
	const text = rowsOf(rowOf(payload)?.["content"])
		.filter((part) => part["type"] === "input_text" || part["type"] === "output_text")
		.map((part) => textAt(part, "text") ?? "")
		.join("\n");
	return [{ at, turn, role, text }];
}

////////////////////////////////
//  Functions

/** Its messages and where each turn starts. A line that does not read is passed over. */
export async function codexRollout(lines: AsyncIterable<string>): Promise<CodexRollout> {
	const rollout: CodexRollout = { messages: [], turns: new Map() };
	let at = -1;
	for await (const line of lines) {
		at += 1;
		if (!line.includes(MESSAGE_MARK) && !line.includes(TURN_MARK)) continue;
		const row = rowOf(parseJson(line));
		const payload = rowOf(row?.["payload"]);
		if (row?.["type"] === "response_item")
			rollout.messages.push(...messageOf(payload, rowOf(row["metadata"])?.["retained_source"], at));
		const turn = textAt(payload, "turn_id");
		if (row?.["type"] === "event_msg" && payload?.["type"] === "task_started" && turn !== undefined)
			if (!rollout.turns.has(turn)) rollout.turns.set(turn, at);
	}
	return rollout;
}

/** The messages no listed turn holds: a seed's, and a rebuild's. */
export const codexInjected = ({ messages }: CodexRollout, turns: readonly string[]): CodexMessage[] =>
	messages.filter((message) => !turns.includes(message.turn));
