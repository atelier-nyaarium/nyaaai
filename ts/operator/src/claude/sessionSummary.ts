// A summary made by the CLI, on a clone.

import type { CutRefused, SessionIndex } from "@nyaaai/contract/shapes/sessionCut";
import { trimText } from "@nyaaai/contract/text";
import { unreadable } from "../handoffReader";
import { foldedClaude } from "./handoff";
import { type CutPorts, createSession, indexSession, planClone, refused } from "./sessionCut";
import { parseRow } from "./sessionRow";

////////////////////////////////
//  Interfaces & Types

export interface CompactRun {
	ok: boolean;
	/** The end of what the CLI printed. */
	said: string;
}

/** `create` writes to the session's own folder. */
export interface ClonePorts extends CutPorts {
	builtPath: (sessionId: string) => string;
	/** Runs `/compact`; settles once the CLI has exited. */
	compact: (sessionId: string) => Promise<CompactRun>;
}

export interface SummaryMade {
	ok: true;
	/** For a cut with `summaryAsIs`. */
	summaryText: string;
}

////////////////////////////////
//  Functions & Helpers

async function* firstLines(lines: AsyncIterable<string>, count: number): AsyncGenerator<string> {
	let line = 0;
	for await (const text of lines) {
		line += 1;
		yield text;
		if (line >= count) return;
	}
}

/** Where the command's own summary stands. */
async function summaryLineOf(ports: ClonePorts, cloneId: string, before: SessionIndex): Promise<number | undefined> {
	const { boundary, standing } = await indexSession(ports.readBuilt(cloneId));
	if (!boundary || boundary.uuid === before.boundary?.uuid || boundary.summaryLine === null) return undefined;
	if (boundary.preservedLines.length < boundary.preserved.length || trimText(standing ?? "") === "") return undefined;
	let summary = "";
	for await (const line of firstLines(ports.readBuilt(cloneId), boundary.summaryLine)) summary = line;
	return parseRow(summary)?.["parentUuid"] === boundary.uuid ? boundary.summaryLine : undefined;
}

/** Summarizes a session above a message; its file is only read. */
export async function summarizeAbove(
	ports: ClonePorts,
	request: { targetUuid: string },
): Promise<SummaryMade | CutRefused> {
	const index = await indexSession(ports.read());
	const plan = planClone(index, request, await ports.cliVersion());
	if (!plan.ok) return plan;

	const cloneId = await createSession(ports, index, plan);
	try {
		const { said } = await ports.compact(cloneId);
		const summaryLine = await summaryLineOf(ports, cloneId, index);
		if (summaryLine === undefined)
			return refused(
				"compact_failed",
				`Claude Code failed to produce a summary${said === "" ? "." : `: ${said}`}`,
			);

		// Rows below are the command's own.
		const text = await foldedClaude(firstLines(ports.readBuilt(cloneId), summaryLine));
		if (text === undefined) return refused("compact_failed", unreadable().detail);
		return { ok: true, summaryText: text.split(ports.builtPath(cloneId)).join(ports.sourcePath) };
	} finally {
		// A leftover clone loses no summary.
		await ports.discard(cloneId).catch(() => undefined);
	}
}
