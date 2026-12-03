// Handoff shape round-trip cases.

import type { CaseSource } from "../caseAdapter";

const handoff = (shape: string, values: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `handoff-${shape}`,
	input: { set: "handoff", shape, texts: values.map((value) => JSON.stringify(value)) },
});

const from = { cli: "Claude Code", path: "/sessions/old.jsonl" };
const call = { kind: "call", name: "Bash", input: "{}" };
const held = { from, entries: [call], files: ["/work/a.ts"], left: 0, unfinished: true };

export const handoffShapeCases: CaseSource[] = [
	handoff("HandoffSource", [from, { ...from, sessionId: "s1", version: "2.1.323", extra: 1 }, { cli: "a" }]),
	handoff("HandoffEntry", [
		{ kind: "message", text: "a" },
		{ kind: "message", text: "a", time: "2026-11-13T00:00:01.000Z", origin: "channel" },
		{ kind: "message", text: "a", origin: null },
		{ kind: "answer", text: "a" },
		{ kind: "answer" },
		call,
		{ ...call, result: "" },
		{ ...call, result: null },
		{ kind: "thought", text: "a" },
	]),
	handoff("Handoff", [held, { ...held, summary: "s" }, { ...held, left: -1 }, { ...held, summary: null }]),
	handoff("HandoffRefusal", ["no_conversation", "unreadable_rows", "no_rows"]),
	handoff("HandoffRefused", [
		{ ok: false, reason: "unreadable_rows", detail: "" },
		{ ok: true, reason: "unreadable_rows", detail: "" },
	]),
	handoff("HandoffMade", [{ ok: true, handoff: held }, { ok: false, handoff: held }, { ok: true }]),
];
