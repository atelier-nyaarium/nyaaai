// OpenCode sessions as handoffs.

import { callInput, callResult, cleanerOf, type TextEdit } from "@nyaaai/contract/handoff";
import { parseJson } from "@nyaaai/contract/json";
import type { HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { trimText } from "@nyaaai/contract/text";
import { isoTime } from "@nyaaai/contract/time";
import { type HandoffOptions, madeHandoff, type Row, rowOf, rowsOf, textAt, unreadable } from "../handoffReader";

////////////////////////////////
//  Interfaces & Types

interface HeldAnswer {
	entries: HandoffEntry[];
	files: string[];
	/** Failed, cancelled or still running. */
	stopped: boolean;
}

////////////////////////////////
//  Constants

/** Lines of a patch that name a file. */
const PATCH_HEADS = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];

////////////////////////////////
//  Functions & Helpers

const placeOf = (messages: Row[], id: string | undefined): number =>
	id === undefined ? -1 : messages.findIndex((message) => message["id"] === id);

/** Only its own provider can read a native one. */
const isSummary = (message: Row): boolean =>
	message["type"] === "compaction" &&
	message["status"] === "completed" &&
	rowOf(message["native"])?.["messages"] === undefined;

/** What the model still saw. */
function standing(info: Row, listed: Row[]): { summary?: string; live: Row[] } {
	const reverted = placeOf(listed, textAt(info["revert"], "messageID"));
	const messages = reverted < 0 ? listed : listed.slice(0, reverted);
	const at = messages.findLastIndex(isSummary);
	if (at < 0) return { live: messages };
	const summary = textAt(messages[at], "summary");
	const kept = placeOf(messages, textAt(messages[at]?.["metadata"], "keepID"));
	return { ...(summary === undefined ? {} : { summary }), live: messages.slice(kept < 0 || kept > at ? at : kept) };
}

/** A shell command the person ran is a message. */
function messageOf(message: Row, clean: TextEdit): HandoffEntry[] {
	const type = message["type"];
	let text = textAt(message, "text") ?? "";
	if (type === "shell") {
		if (rowOf(message["metadata"])?.["background"] === true) return [];
		const output = callResult(textAt(message["output"], "output") ?? "", clean);
		text = trimText(`${textAt(message, "command") ?? ""}\n${output}`);
	}
	if (trimText(text) === "") return [];
	const created = rowOf(message["time"])?.["created"];
	const time = typeof created === "number" ? isoTime(created) : undefined;
	return [
		{
			kind: "message",
			text: clean(text),
			...(time === undefined ? {} : { time }),
			...(type === "user" ? {} : { origin: type as string }),
		},
	];
}

function editedFiles(name: string, input: unknown): string[] {
	if (name === "write" || name === "edit") return [textAt(input, "path") ?? []].flat();
	if (name !== "patch") return [];
	return (textAt(input, "patchText") ?? "")
		.split("\n")
		.flatMap((line) =>
			PATCH_HEADS.filter((head) => line.startsWith(head)).map((head) => trimText(line.slice(head.length))),
		);
}

function callOf(part: Row, clean: TextEdit): { entry: HandoffEntry; files: string[] } {
	const name = textAt(part, "name") ?? "";
	const state = rowOf(part["state"]);
	const input = state?.["input"];
	const entry = { kind: "call" as const, name: clean(name), input: callInput(input, clean) };
	if (state?.["status"] === "error")
		return { entry: { ...entry, result: callResult(textAt(state["error"], "message") ?? "", clean) }, files: [] };
	if (state?.["status"] !== "completed") return { entry, files: [] };
	const said = rowsOf(state["content"]).flatMap((held) => textAt(held, "text") ?? []);
	return {
		entry: { ...entry, result: callResult(said.join("\n"), clean) },
		files: editedFiles(name, input).map(clean),
	};
}

function answerOf(message: Row, clean: TextEdit): HeldAnswer {
	const error = rowOf(message["error"]);
	const parts = rowsOf(message["content"]);
	// Text after the last call is written again.
	const retried = error !== undefined && error["type"] !== "aborted";
	const said = retried ? parts.slice(0, parts.findLastIndex((part) => part["type"] === "tool") + 1) : parts;
	const held: HeldAnswer = {
		entries: [],
		files: [],
		stopped: error !== undefined || rowOf(message["time"])?.["completed"] === undefined,
	};
	for (const part of said) {
		const text = part["type"] === "text" ? (textAt(part, "text") ?? "") : "";
		if (trimText(text) !== "") held.entries.push({ kind: "answer", text: clean(text) });
		if (part["type"] !== "tool") continue;
		const { entry, files } = callOf(part, clean);
		held.entries.push(entry);
		held.files.push(...files);
	}
	return held;
}

/** Partial work of a running turn may be missing. */
function isRunning(info: Row): boolean {
	const { busy, idle } = rowOf(info["time"]) ?? {};
	return typeof busy === "number" && !(typeof idle === "number" && idle >= busy);
}

/** What `opencode session export` printed, since the last compaction. */
export function handoffOfOpenCode(text: string, options: HandoffOptions): HandoffMade | HandoffRefused {
	const clean = cleanerOf(options.secrets);
	const exported = rowOf(parseJson(text));
	const info = rowOf(exported?.["info"]);
	const listed = exported?.["messages"];
	const messages = rowsOf(listed);
	if (!info || !Array.isArray(listed) || messages.length < listed.length) return unreadable();

	const { summary, live } = standing(info, messages);
	const entries: HandoffEntry[] = [];
	const files = new Set<string>();
	let stopped = false;
	for (const message of live) {
		const type = message["type"];
		if (type === "user" || type === "synthetic" || type === "shell") entries.push(...messageOf(message, clean));
		if (type !== "assistant") continue;
		const held = answerOf(message, clean);
		entries.push(...held.entries);
		for (const file of held.files) files.add(file);
		stopped = held.stopped;
	}
	const last = entries.at(-1);
	const sessionId = textAt(info, "id");
	return madeHandoff(
		{
			from: {
				cli: "OpenCode",
				...(sessionId === undefined ? {} : { sessionId }),
				path: clean(options.path),
			},
			...(summary === undefined ? {} : { summary: clean(summary) }),
			entries,
			files: [...files],
			unfinished: isRunning(info) || stopped || (last !== undefined && last.kind !== "answer"),
		},
		clean,
		options.maxBytes,
	);
}
