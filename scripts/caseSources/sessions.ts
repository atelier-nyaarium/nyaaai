// Session store cases. Every session is made up.

import { compactedSession, SyntheticSession } from "@nyaaai/testkit/claudeSession";
import type { TreeEntry } from "@nyaaai/testkit/tree";
import type { CaseSource } from "../caseAdapter";
import { codexStoreCases } from "./codex";
import { loadCases } from "./sessionLoads";

const fileOf = (lines: string[]): string => lines.map((line) => `${line}\n`).join("");

const rows = (...items: object[]): string => fileOf(items.map((item) => JSON.stringify(item)));

function titled(...titles: object[]): string {
	const session = new SyntheticSession();
	session.header();
	session.user("Write the printer.");
	session.says("It is written.");
	return fileOf([...session.lines, ...titles.map((title) => JSON.stringify(title))]);
}

const claudeTree = (base: string): TreeEntry[] => [
	{
		path: `${base}/projects/-work/named.jsonl`,
		text: titled(
			{ type: "custom-title", customTitle: "Old name" },
			{ type: "ai-title", aiTitle: "Made name" },
			{ type: "custom-title", customTitle: "The printer" },
			{ type: "ai-title", aiTitle: "A later made name" },
		),
	},
	{ path: `${base}/projects/-work/made.jsonl`, text: titled({ type: "ai-title", aiTitle: "Made name" }) },
	{ path: `${base}/projects/-work/agent-a1.jsonl`, text: titled() },
	{ path: `${base}/projects/-work/notes.txt`, text: "x" },
	{ path: `${base}/projects/-work/folder.jsonl` },
	{ path: `${base}/projects/-other/elsewhere.jsonl`, text: rows({ type: "user", cwd: "/other" }) },
	{ path: `${base}/projects/-other/continued.jsonl`, text: rows({ cwd: "/work" }, { cwd: "/other" }) },
	{ path: `${base}/projects/-other/empty.jsonl`, text: "" },
	{ path: `${base}/projects/stray`, text: "" },
];

const workspace = (id: string, name: string): string => `id: ${id}\ncwd: /work\n${name}created_at: 2026-11-13\n`;

const turn = rows(
	{ type: "session.start", data: { context: { cwd: "/work" } } },
	{ type: "user.message", id: "m1", data: { content: "Write the printer." } },
	{ type: "session.resume", data: { context: { cwd: "/moved" } } },
	{ type: "assistant.message", id: "m2", data: { content: "It is written." } },
);

const copilotTree = (base: string): TreeEntry[] =>
	Object.entries({
		plain: "name: The printer\n",
		single: "name: 'It''s: done'\n",
		double: 'name: "Say \\"done\\""\n',
		folded: "name: A long name\n  that goes on\n",
		block: "name: |-\n  Two\n  lines\n",
		nothing: "name:\n",
		unnamed: "other:\n  name: not this\n",
	})
		.flatMap(([id, name]): TreeEntry[] => [
			{ path: `${base}/session-state/${id}/workspace.yaml`, text: workspace(id, name) },
			{ path: `${base}/session-state/${id}/events.jsonl`, text: turn },
		])
		.concat(
			{ path: `${base}/session-state/no-workspace/events.jsonl`, text: turn },
			{ path: `${base}/session-state/no-events/workspace.yaml`, text: workspace("no-events", "") },
		);

const both = [...claudeTree(".claude"), ...copilotTree(".copilot")];

/** Continued in another folder; held twice. */
const moved: TreeEntry[] = [
	{ path: ".claude/projects/-work/moved.jsonl", text: rows({ type: "system", cwd: "/other" }) + titled() },
	{ path: ".claude/projects/-work/twice.jsonl", text: titled() },
	{ path: ".claude/projects/-work-more/twice.jsonl", text: rows({ type: "system", cwd: "/work/more" }) + titled() },
];

const refused = (name: string, cli: string, id: string, tree: TreeEntry[] = [], file = false): CaseSource => ({
	kind: "sessions.read",
	name,
	input: { tree, cli, id, ...(file ? { file: true } : {}) },
});

/** Every sort of row a person did or did not send. */
function talk(): string {
	const { session } = compactedSession();
	session.absorbs("queued while it worked");
	session.says("seen");
	session.user("<command-name>/model</command-name>");
	session.user("<local-command-stdout>set</local-command-stdout>");
	session.chain({ type: "user", isMeta: true, message: { role: "user", content: "a note of the CLI" } });
	const sent = (kind: string) =>
		session.chain({
			type: "user",
			isMeta: true,
			origin: { kind },
			message: { role: "user", content: `from a ${kind}` },
		});
	sent("channel");
	sent("task-notification");
	session.user(`${"long ".repeat(50)}end`);
	session.says("read");
	return fileOf(session.lines);
}

const talked: TreeEntry[] = [{ path: ".claude/projects/-work/talk.jsonl", text: talk() }];

const move = (name: string, cli: string, id: string, folder: string, tree: TreeEntry[]): CaseSource => ({
	kind: "sessions.move",
	name,
	input: { tree, cli, id, folder },
});

/** With what its agents wrote beside it. */
const worked: TreeEntry[] = [
	{
		path: ".claude/projects/-work/s1.jsonl",
		text: rows(
			{ type: "mode", sessionId: "s1" },
			{ type: "user", cwd: "/work", message: { role: "user", content: "It ran in /work." } },
			{ type: "attachment", cwd: "/work", snapshot: { cwd: "/work" } },
			{ type: "ai-title", aiTitle: "Moved" },
		),
	},
	{ path: ".claude/projects/-work/s1/subagents/agent-a1.jsonl", text: rows({ type: "user", cwd: "/work" }) },
	{ path: ".claude/projects/-work/other.jsonl", text: rows({ type: "user", cwd: "/work" }) },
];

const state = (id: string, workspace: string | undefined): TreeEntry[] => [
	...(workspace === undefined ? [] : [{ path: `.copilot/session-state/${id}/workspace.yaml`, text: workspace }]),
	{ path: `.copilot/session-state/${id}/events.jsonl`, text: turn },
];

const moveCases: CaseSource[] = [
	move("claude", "claude", "s1", "/other/place", worked),
	move("claude-folder-needs-escaping", "claude", "s1", '/a "b"\\c', worked),
	/** Its file was moved by hand. */
	move("claude-rows-only", "claude", "s1", "/work", [
		{ path: ".claude/projects/-work/s1.jsonl", text: rows({ type: "user", cwd: "/other" }, { cwd: "/other" }) },
	]),
	move("claude-folder-holds-it", "claude", "s1", "/other", [
		...worked,
		{ path: ".claude/projects/-other/s1.jsonl", text: rows({ type: "user", cwd: "/other" }) },
	]),
	move("claude-folder-holds-its-agents", "claude", "s1", "/other", [
		...worked,
		{ path: ".claude/projects/-other/s1/kept.txt", text: "x" },
	]),
	move("claude-not-found", "claude", "gone", "/other", worked),
	move("claude-id-is-a-path", "claude", "../-work/s1", "/other", worked),
	move("copilot", "copilot", "s1", "/other/place", state("s1", workspace("s1", "name: The printer\n"))),
	move("copilot-folder-needs-quotes", "copilot", "s1", "/a: b #c", state("s1", workspace("s1", ""))),
	move("copilot-folder-starts-quoted", "copilot", "s1", '"/a"', state("s1", workspace("s1", ""))),
	move("copilot-folded", "copilot", "s1", "/other", state("s1", "cwd: /a long\n  folded folder\nname: Kept\n")),
	move("copilot-last-line", "copilot", "s1", "/other", state("s1", "name: Kept\ncwd: /work")),
	move("copilot-names-no-folder", "copilot", "s1", "/other", state("s1", "name: Kept")),
	move("copilot-no-workspace", "copilot", "s1", "/other", state("s1", undefined)),
	move("copilot-not-found", "copilot", "gone", "/other", state("s1", workspace("s1", ""))),
	move("copilot-id-is-a-path", "copilot", "../s1", "/other", state("s1", workspace("s1", ""))),
];

export const sessionCases: CaseSource[] = [
	{ kind: "sessions.list", name: "no-stores", input: { tree: [] } },
	{ kind: "sessions.list", name: "every-cli", input: { tree: both } },
	{ kind: "sessions.list", name: "one-cli", input: { tree: both, cli: "copilot" } },
	{ kind: "sessions.list", name: "one-folder", input: { tree: both, folder: "/other" } },
	{
		kind: "sessions.list",
		name: "stores-elsewhere",
		input: { tree: [...claudeTree("elsewhere/claude"), ...copilotTree("elsewhere/copilot")], elsewhere: true },
	},
	{
		kind: "sessions.list",
		name: "unreadable-file",
		// Its first byte cannot be read.
		input: {
			tree: [...claudeTree(".claude"), { path: ".claude/projects/-work/bad.jsonl", link: "/proc/self/mem" }],
		},
	},
	{ kind: "sessions.list", name: "one-time", input: { tree: moved } },
	{ kind: "sessions.read", name: "continued", input: { tree: moved, cli: "claude", id: "moved" } },
	{ kind: "sessions.read", name: "one-time", input: { tree: moved, cli: "claude", id: "twice" } },
	{ kind: "sessions.read", name: "claude", input: { tree: both, cli: "claude", id: "named" } },
	{ kind: "sessions.read", name: "copilot", input: { tree: both, cli: "copilot", id: "plain" } },
	{
		kind: "sessions.read",
		name: "file",
		input: { tree: both, cli: "claude", id: ".claude/projects/-work/made.jsonl", file: true },
	},
	refused("claude-not-found", "claude", "gone", both),
	refused("claude-id-is-a-path", "claude", "../-work/named", both),
	refused("copilot-not-found", "copilot", "no-events", both),
	refused("file-not-found", "claude", "gone.jsonl", [], true),
	refused("opencode-not-installed", "opencode", "ses_1"),
	refused("no-conversation", "claude", "empty", both),
	refused("damaged", "claude", "torn", [{ path: ".claude/projects/-work/torn.jsonl", text: "{\n{\n" }]),
	{ kind: "sessions.messages", name: "since-the-compaction", input: { tree: talked, cli: "claude", id: "talk" } },
	{ kind: "sessions.messages", name: "not-found", input: { tree: talked, cli: "claude", id: "gone" } },
	{ kind: "sessions.messages", name: "not-supported", input: { tree: both, cli: "copilot", id: "plain" } },
	...["claude", "opencode", "copilot", "codex"].flatMap((cli): CaseSource[] => [
		{ kind: "sessions.open", name: cli, input: { cli, id: "s1", folder: "/a folder" } },
		{ kind: "sessions.open", name: `${cli}-model`, input: { cli, id: "s1", folder: "/work", model: "made/up-1" } },
	]),
	...moveCases,
	...loadCases,
	...codexStoreCases,
];
