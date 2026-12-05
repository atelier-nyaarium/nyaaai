// A conversation record as the handoff a CLI session is seeded with.

import { cappedHandoff, HANDOFF_MAX_BYTES } from "@nyaaai/contract/handoff";
import type { Handoff, HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import type { HistoryRun } from "@nyaaai/contract/shapes/history";
import type { Thread } from "@nyaaai/contract/shapes/thread";
import { callKey, knownEntries, runOf } from "./entries";
import { historyOf, lastingText, runOrder } from "./fold";

////////////////////////////////
//  Interfaces & Types

export interface HandoffOptions {
	/** Where the record can be read, when a file holds it. */
	path?: string;
	/** `HANDOFF_MAX_BYTES` when absent. */
	maxBytes?: number;
}

////////////////////////////////
//  Constants

export const HANDOFF_CLI = "nyaaai";

////////////////////////////////
//  Functions & Helpers

/** A run in sent order: a person's messages, text and calls. No thoughts. */
function runEntries(run: HistoryRun, elided: ReadonlySet<string>): HandoffEntry[] {
	return runOrder(run).flatMap((item): HandoffEntry[] => {
		if (!("parts" in item))
			return item.messages.flatMap((message): HandoffEntry[] =>
				message.engine === true ? [] : [{ kind: "message", text: lastingText(message) }],
			);
		return item.parts.flatMap((part): HandoffEntry[] => {
			if (part.kind === "thought") return [];
			if (part.kind === "text") return part.text.length === 0 ? [] : [{ kind: "answer", text: part.text }];
			const result = elided.has(callKey(item.id, part.index)) ? "" : part.result;
			return [
				{
					kind: "call",
					name: part.tool,
					input: part.arguments,
					...(part.unsettled === true ? {} : { result }),
					...(part.isError && part.unsettled !== true ? { failed: true as const } : {}),
				},
			];
		});
	});
}

/** Files its calls wrote, first write first. */
function writtenFiles(runs: readonly HistoryRun[]): string[] {
	const files: string[] = [];
	for (const run of runs) {
		for (const step of run.steps) {
			for (const part of step.parts) {
				if (part.kind !== "call" || part.isError || part.effect?.kind !== "written") continue;
				for (const file of part.effect.files) if (!files.includes(file)) files.push(file);
			}
		}
	}
	return files;
}

/**
 * What the fold sends a model, as a handoff: the standing summary, the restored reads, then every shown run.
 * Inputs and results are whole; an elided result is empty. Over the cap the oldest go.
 * A parked run's question closes it. A message no run has taken is not in it.
 * Refused when the record holds nothing to hand over.
 */
export function handoffOf(thread: Thread, options: HandoffOptions = {}): HandoffMade | HandoffRefused {
	const history = historyOf(thread);
	const elided = new Set(history.covers.elided);
	const last = history.runs.at(-1)?.runId;
	const entries: HandoffEntry[] = history.restored.map((read) => ({
		kind: "call",
		name: read.tool,
		input: read.arguments,
		result: read.text,
		...(read.isError ? { failed: true as const } : {}),
	}));
	for (const run of history.runs) entries.push(...runEntries(run, elided));
	const asked = knownEntries(thread).findLast((entry) => entry.kind === "turnEnd" && entry.runId === last);
	if (asked?.kind === "turnEnd" && asked.outcome === "parked" && asked.question !== undefined)
		entries.push({ kind: "answer", text: asked.question });
	if (history.summary === undefined && entries.length === 0)
		return { ok: false, reason: "no_conversation", detail: "The conversation holds nothing to hand over." };

	const end = last === undefined ? undefined : runOf(thread, last)?.end;
	const handoff: Handoff = {
		from: { cli: HANDOFF_CLI, sessionId: thread.id, ...(options.path === undefined ? {} : { path: options.path }) },
		...(history.summary === undefined ? {} : { summary: history.summary.text }),
		entries,
		files: writtenFiles(history.runs),
		left: 0,
		unfinished: last !== undefined && end !== "done" && end !== "parked",
	};
	return { ok: true, handoff: cappedHandoff(handoff, options.maxBytes ?? HANDOFF_MAX_BYTES) };
}
