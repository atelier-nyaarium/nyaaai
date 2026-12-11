// Session shape round-trip cases.

import type { CaseSource } from "../caseAdapter";

const sessions = (shape: string, values: unknown[]): CaseSource => ({
	kind: "contract.roundTrip",
	name: `sessions-${shape}`,
	input: { set: "sessions", shape, texts: values.map((value) => JSON.stringify(value)) },
});

const from = { cli: "Claude Code", path: "/sessions/old.jsonl" };
const handoff = { from, entries: [{ kind: "answer", text: "a" }], files: [], left: 0, unfinished: false };
const found = { cli: "claude", program: "/bin/claude", proven: false };
const info = { cli: "copilot", id: "s1", updatedAt: 1 };
const open = { program: "/bin/claude", args: ["--resume", "s1"], cwd: "/work" };
const written = { ok: true, cli: "claude", id: "s1", folder: "/work", open };
const refused = { ok: false, reason: "cannot_compact", detail: "" };

export const sessionsShapeCases: CaseSource[] = [
	sessions("CliName", ["claude", "opencode", "copilot", "codex", "other"]),
	sessions("InstalledCli", [found, { ...found, version: "1.2.3" }, { ...found, version: null }]),
	sessions("SessionInfo", [info, { ...info, folder: "/work", title: "t", extra: 1 }, { ...info, updatedAt: 1.5 }]),
	sessions("Command", [open, { program: "a", args: [] }]),
	sessions("SessionRead", [
		{ ok: true, handoff },
		{ ok: true, handoff, folder: "/work" },
		{ ok: false, handoff },
	]),
	sessions("SessionWritten", [written, { ...written, open: "claude" }]),
	sessions("SessionMessage", [{ id: "u1", text: "t" }, { id: "u1", text: "t", time: "x" }, { text: "t" }]),
	sessions("SessionRefusal", ["not_found", "cancelled", "lost"]),
	sessions("SessionRefused", [
		refused,
		{ ...refused, cut: "target_missing", handoff },
		{ ...refused, ok: true },
		{ ...refused, cut: "none" },
	]),
];
