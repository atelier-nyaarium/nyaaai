// An OpenCode session compacted under its own id: where it cuts, the clone a summary is asked of, and the export with the summary in.

import type { Ids } from "@nyaaai/contract/id";
import { canonicalJson, parseJson, stringifyJson } from "@nyaaai/contract/json";
import { utf8Length } from "@nyaaai/contract/text";
import type { Clock } from "@nyaaai/contract/time";
import { type Row, rowOf, rowsOf, textAt } from "../handoffReader";

////////////////////////////////
//  Interfaces & Types

export interface OpenCodeCut {
	/** The first message kept. */
	keepId: string;
	/** What the model still saw above it, oldest first. */
	above: Row[];
	/** `provider/id` of the last reply. */
	model?: string;
}

export interface OpenCodeCompactPorts {
	ids: Ids;
	clock: Clock;
}

////////////////////////////////
//  Functions & Helpers

/** Where the model's view starts: the last completed compaction `at`, and the first message it kept. No compaction: `at` is -1 and `from` 0. */
export function openCodeStanding(messages: readonly Row[]): { at: number; from: number } {
	const at = messages.findLastIndex(
		(message) => message["type"] === "compaction" && message["status"] === "completed",
	);
	if (at < 0) return { at, from: 0 };
	const keep = textAt(messages[at]?.["metadata"], "keepID");
	const kept = keep === undefined ? -1 : messages.findIndex((message) => message["id"] === keep);
	return { at, from: kept < 0 || kept > at ? at : kept };
}

export const openCodeBytes = (messages: readonly Row[]): number => utf8Length(canonicalJson(messages));

/**
 * The cut of an export: the earliest message of the person's whose tail fits `keepBytes`, else the last one.
 * Undefined: nothing new stands above it, a message there has no id, or a revert is pending.
 */
export function openCodeCut(text: string, keepBytes: number): OpenCodeCut | undefined {
	const file = rowOf(parseJson(text));
	if (rowOf(file?.["info"])?.["revert"] !== undefined) return undefined;
	const messages = rowsOf(file?.["messages"]);
	const { at, from } = openCodeStanding(messages);
	const mine = messages.flatMap((message, index) => (index > at && message["type"] === "user" ? [index] : []));
	const cut = mine.find((index) => openCodeBytes(messages.slice(index)) <= keepBytes) ?? mine.at(-1);
	const keepId = cut === undefined ? undefined : textAt(messages[cut], "id");
	if (cut === undefined || keepId === undefined || cut <= at + 1) return undefined;
	const reply = messages.findLast((message) => message["type"] === "assistant")?.["model"];
	const [provider, id] = [textAt(reply, "providerID"), textAt(reply, "id")];
	return {
		keepId,
		above: messages.slice(from, cut),
		...(id === undefined ? {} : { model: provider === undefined ? id : `${provider}/${id}` }),
	};
}

/** Text for `opencode session import`: the messages above the cut as a session of their own. Every id is new, since a message id is taken across sessions. */
export function openCodeClone(text: string, cut: OpenCodeCut, ids: Ids): string {
	const info = rowOf(rowOf(parseJson(text))?.["info"]) ?? {};
	const renamed = new Map<string, string>();
	const messages = cut.above.map((message): Row => {
		const id = `msg_${ids.newId()}`;
		const was = textAt(message, "id");
		if (was !== undefined) renamed.set(was, id);
		return { ...message, id };
	});
	return stringifyJson({
		info: { ...info, id: `ses_${ids.newId()}` },
		messages: messages.map((message) => {
			const keep = textAt(message["metadata"], "keepID");
			const kept = keep === undefined ? undefined : renamed.get(keep);
			return kept === undefined
				? message
				: { ...message, metadata: { ...rowOf(message["metadata"]), keepID: kept } };
		}),
	});
}

/**
 * What OpenCode's own compaction left in a clone's export, past the `standing` messages the clone began with.
 * The summary once completed; `failed` when it ended any other way; undefined while it runs.
 */
export function openCodeSummary(text: string, standing: number): { summary: string } | "failed" | undefined {
	const since = rowsOf(rowOf(parseJson(text))?.["messages"]).slice(standing);
	const at = since.findIndex((message) => message["type"] === "compaction");
	const made = since[at];
	if (made === undefined) return undefined;
	const summary = textAt(made, "summary");
	if (made["status"] === "completed" && summary !== undefined && summary !== "") return { summary };
	const ended = made["status"] === "completed" || since.slice(at + 1).some((message) => message["type"] === "idle");
	return ended ? "failed" : undefined;
}

/** The export with `summary` in as OpenCode's own compaction message, after everything, keeping from the cut. */
export function openCodeCompacted(
	text: string,
	cut: OpenCodeCut,
	summary: string,
	ports: OpenCodeCompactPorts,
): string {
	const file = rowOf(parseJson(text)) ?? {};
	return stringifyJson({
		...file,
		messages: [
			...rowsOf(file["messages"]),
			{
				id: `msg_${ports.ids.newId()}`,
				type: "compaction",
				metadata: { keepID: cut.keepId },
				time: { created: ports.clock.nowMs() },
				status: "completed",
				reason: "manual",
				summary,
			},
		],
	});
}
