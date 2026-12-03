// A summary made by the CLI, on a clone.

import type { CutRefused } from "@nyaaai/contract/shapes/sessionCut";
import { trimText } from "@nyaaai/contract/text";
import { handoffNotes, paragraphs, turnTexts } from "../handoff";
import { handoffOfClaude } from "./handoff";
import { type CutPorts, createSession, indexSession, planClone, refused } from "./sessionCut";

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
		const clone = await indexSession(ports.readBuilt(cloneId));
		const copied = index.boundary ? 1 : 0;
		const summaryLine = clone.boundary?.summaryLine ?? null;
		if (clone.boundaries <= copied || summaryLine === null || trimText(clone.standing ?? "") === "")
			return refused("compact_failed", `Claude Code made no summary${said === "" ? "." : `: ${said}`}`);

		// Rows below are the command's own.
		const compacted = firstLines(ports.readBuilt(cloneId), summaryLine);
		const path = ports.builtPath(cloneId);
		const made = await handoffOfClaude(compacted, { path });
		if (!made.ok) return refused("compact_failed", made.detail);
		const { summary = "", entries } = made.handoff;
		const text = paragraphs([summary, ...handoffNotes({ ...made.handoff, files: [] }), ...turnTexts(entries)]);
		return { ok: true, summaryText: text.split(path).join(ports.sourcePath) };
	} finally {
		// A leftover clone loses no summary.
		await ports.discard(cloneId).catch(() => undefined);
	}
}
