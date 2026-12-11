// Codex threads as handoffs.

import { wholeInput } from "@nyaaai/contract/handoff";
import type { HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { trimText } from "@nyaaai/contract/text";
import { isoTime } from "@nyaaai/contract/time";
import {
	type HandoffCall,
	type HandoffOptions,
	madeHandoff,
	type Row,
	rowOf,
	rowsOf,
	textAt,
	unreadable,
} from "../handoffReader";
import { type CodexRollout, codexInjected } from "./rollout";

////////////////////////////////
//  Constants

const SECOND_MS = 1000;

////////////////////////////////
//  Functions & Helpers

/** The text parts of one type, a line each. */
const textsOf = (parts: unknown, type: string): string =>
	rowsOf(parts)
		.filter((part) => part["type"] === type)
		.map((part) => textAt(part, "text") ?? "")
		.join("\n");

/** One in progress never finished; any other end but `completed` failed. */
function callOf(item: Row): HandoffCall | undefined {
	const status = item["status"];
	const made = (name: string, input: unknown, result: string): HandoffCall => ({
		kind: "call",
		name,
		input: wholeInput(input),
		...(status === "inProgress" ? {} : { result }),
		...(status === "completed" || status === "inProgress" ? {} : { failed: true }),
	});
	switch (item["type"]) {
		case "commandExecution": {
			const [command, cwd] = [textAt(item, "command") ?? "", textAt(item, "cwd")];
			return made(
				"shell",
				{ command, ...(cwd === undefined ? {} : { cwd }) },
				textAt(item, "aggregatedOutput") ?? "",
			);
		}
		case "fileChange":
			return made("apply_patch", { changes: rowsOf(item["changes"]) }, "");
		case "mcpToolCall": {
			const said = textAt(item["error"], "message") ?? textsOf(rowOf(item["result"])?.["content"], "text");
			return made(`${textAt(item, "server") ?? ""}.${textAt(item, "tool") ?? ""}`, item["arguments"], said);
		}
		case "dynamicToolCall":
			return made(textAt(item, "tool") ?? "", item["arguments"], textsOf(item["contentItems"], "inputText"));
		default:
			return undefined;
	}
}

////////////////////////////////
//  Functions

/**
 * What a thread's turns hold, oldest first, with the injected messages of its rollout where they stand.
 * Its own compaction's summary is sealed, so the turns before one stay.
 * Reasoning, plans and its other items are left out.
 */
export function handoffOfCodex(
	thread: unknown,
	turns: readonly unknown[],
	rollout: CodexRollout,
	options: HandoffOptions,
): HandoffMade | HandoffRefused {
	const entries: HandoffEntry[] = [];
	const files: string[] = [];
	const injected = codexInjected(
		rollout,
		turns.flatMap((turn) => textAt(turn, "id") ?? []),
	);
	/** Those above a line. */
	const said = (line: number): void => {
		while (injected[0] !== undefined && injected[0].at < line) {
			const { role, text } = injected.shift() as (typeof injected)[number];
			if (trimText(text) !== "") entries.push({ kind: role === "user" ? "message" : "answer", text });
		}
	};
	let ended: unknown = "completed";
	for (const held of turns) {
		const turn = rowOf(held);
		if (turn === undefined || !Array.isArray(turn["items"])) return unreadable();
		// A turn the rollout does not place follows them all.
		said(rollout.turns.get(textAt(turn, "id") ?? "") ?? Number.POSITIVE_INFINITY);
		ended = turn["status"];
		const started = turn["startedAt"];
		const time = typeof started === "number" ? isoTime(started * SECOND_MS) : undefined;
		for (const item of rowsOf(turn["items"])) {
			if (item["type"] === "userMessage") {
				const text = textsOf(item["content"], "text");
				if (trimText(text) !== "")
					entries.push({ kind: "message", text, ...(time === undefined ? {} : { time }) });
			}
			if (item["type"] === "agentMessage") {
				const text = textAt(item, "text") ?? "";
				if (trimText(text) !== "") entries.push({ kind: "answer", text });
			}
			const call = callOf(item);
			if (call === undefined) continue;
			entries.push(call);
			if (item["type"] !== "fileChange" || item["status"] !== "completed") continue;
			for (const change of rowsOf(item["changes"])) {
				const file = textAt(change, "path");
				if (file !== undefined) files.push(file);
			}
		}
	}
	said(Number.POSITIVE_INFINITY);
	const [sessionId, version] = [textAt(thread, "id"), textAt(thread, "cliVersion")];
	const from = {
		cli: "Codex",
		...(sessionId === undefined ? {} : { sessionId }),
		...(version === undefined ? {} : { version }),
		path: options.path,
	};
	const last = entries.at(-1);
	const unfinished = ended !== "completed" || (last !== undefined && last.kind !== "answer");
	return madeHandoff({ from, entries, files: [...new Set(files)], unfinished }, options.maxBytes);
}
