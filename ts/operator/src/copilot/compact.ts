// A Copilot session compacted under its own id: where its events cut, and the events with a summary in.

import type { Ids } from "@nyaaai/contract/id";
import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { utf8Length } from "@nyaaai/contract/text";
import { type Clock, isoTime } from "@nyaaai/contract/time";
import { type Row, rowOf, textAt } from "../handoffReader";

////////////////////////////////
//  Interfaces & Types

export interface CopilotCut {
	/** The first event that leaves: the first message of the person's the model still sees. */
	from: number;
	/** The first event kept. */
	keep: number;
}

export interface CopilotCompactPorts {
	ids: Ids;
	clock: Clock;
}

////////////////////////////////
//  Constants

/** After one, the model sees nothing of what is above it but its summary. */
const STARTS_OVER = ["session.compaction_complete", "session.context_cleared"];

////////////////////////////////
//  Functions & Helpers

const rowsOf = (lines: readonly string[]): (Row | undefined)[] => lines.map((line) => rowOf(parseJson(line)));

/**
 * The cut of a session's events: the earliest message of the person's whose tail fits `keepBytes`, else the last one.
 * What led to the kept message since the session last shut down stays with it.
 * Undefined: nothing of the person's stands above it, or the first kept event does not read.
 */
export function copilotCut(lines: readonly string[], keepBytes: number): CopilotCut | undefined {
	const rows = rowsOf(lines);
	const over = rows.findLastIndex((row) => STARTS_OVER.includes(textAt(row, "type") ?? ""));
	const mine = rows.flatMap((row, index) => (index > over && row?.["type"] === "user.message" ? [index] : []));
	const [from] = mine;
	if (from === undefined) return undefined;
	const tails: number[] = [];
	let tail = 0;
	for (let index = lines.length - 1; index >= from; index -= 1) {
		tail += utf8Length(lines[index] ?? "") + 1;
		tails[index] = tail;
	}
	const cut = mine.find((index) => (tails[index] ?? 0) <= keepBytes) ?? mine.at(-1) ?? from;
	// A summary with no answer below it is already all that stands above.
	if (!rows.slice(from, cut).some((row) => row?.["type"] === "assistant.message")) return undefined;
	const ended = rows.slice(from, cut).findLastIndex((row) => row?.["type"] === "session.shutdown");
	const keep = ended < 0 ? cut : from + ended + 1;
	return rows[keep] === undefined ? undefined : { from, keep };
}

/**
 * The events with `summary` in as a message of the person's, where the cut's events were.
 * The message follows the event before it, and the first kept event follows the message.
 * A kept count of a request leaves, since it counted what left; what followed it follows what it followed.
 */
export function copilotCompacted(
	lines: readonly string[],
	cut: CopilotCut,
	summary: string,
	ports: CopilotCompactPorts,
): string[] {
	const id = ports.ids.newId();
	const before = cut.from === 0 ? undefined : textAt(parseJson(lines[cut.from - 1] ?? ""), "id");
	const message = {
		type: "user.message",
		data: { content: summary },
		id,
		timestamp: isoTime(ports.clock.nowMs()),
		parentId: before ?? null,
	};
	/** A count that left, to what it followed. */
	const left = new Map<string, unknown>();
	const kept = lines.slice(cut.keep).flatMap((line, index) => {
		const row = rowOf(parseJson(line));
		const parent = index === 0 ? id : row?.["parentId"];
		const follows = typeof parent === "string" && left.has(parent) ? left.get(parent) : parent;
		if (row?.["type"] === "session.usage_record") {
			const own = textAt(row, "id");
			if (own !== undefined) left.set(own, follows);
			return [];
		}
		return row === undefined || follows === row["parentId"]
			? [line]
			: [stringifyJson({ ...row, parentId: follows })];
	});
	return [...lines.slice(0, cut.from), stringifyJson(message), ...kept];
}
