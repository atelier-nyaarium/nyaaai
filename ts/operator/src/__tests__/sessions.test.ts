import { expect, it } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { compactedSession } from "@nyaaai/testkit/claudeSession";
import { compactAbove, convertSession, findSession, listSessions, moveSession, readSession } from "../sessions";

/** It hangs on all but its version. */
const CLAUDE = `#!/bin/sh
[ "$1" = --version ] && echo "2.1.335 (Claude Code)" && exit
touch "$HOME/started"
sleep 30 & wait
`;

const OPENCODE = `#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") echo '{"data":[{"id":"ses_1","title":"Old","time":{"updated":1},"location":{"directory":"/gone"}}]}' ;;
"session import") cp "$5" "$HOME/imported.json" ;;
esac
`;

const COPILOT = `#!/bin/sh
case "$1 $2" in
"--version ") echo "1.0.124 (GitHub Copilot CLI)" ;;
"sessions import") echo '{"sessionId":"imported"}' ;;
esac
`;

it("lists sessions, moves one, and leaves nothing of a cancelled compaction", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-sessions-")));
	try {
		const [bin, work, temp, elsewhere] = [
			path.join(home, "bin"),
			path.join(home, "work"),
			path.join(home, "temp"),
			path.join(home, "elsewhere"),
		];
		const project = path.join(home, ".claude", "projects", "-work");
		for (const folder of [bin, work, temp, elsewhere, project]) mkdirSync(folder, { recursive: true });
		for (const [name, text] of Object.entries({ claude: CLAUDE, opencode: OPENCODE, copilot: COPILOT }))
			await writeFile(path.join(bin, name), text, { mode: 0o755 });
		const { session, third } = compactedSession();
		const text = session.lines.map((line) => `${line.replaceAll('"/work"', JSON.stringify(work))}\n`).join("");
		await writeFile(path.join(project, "old.jsonl"), text);
		const options = { home, env: { PATH: `${bin}:/usr/bin:/bin`, TMPDIR: temp } };
		const source = { cli: "claude", id: "old" } as const;

		expect((await listSessions({}, options)).map(({ id, folder }) => [id, folder])).toEqual([
			["old", work],
			["ses_1", "/gone"],
		]);

		const moved = await convertSession(source, { cli: "opencode" }, options);
		if (!moved.ok) throw new Error(moved.detail);
		const { info } = JSON.parse(readFileSync(path.join(home, "imported.json"), "utf8"));
		expect(moved.id).toBe(info.id);
		const program = path.join(bin, "opencode");
		expect(moved.open).toEqual({ program, args: ["--session", info.id, work], cwd: work });

		const back = await convertSession(source, { cli: "claude" }, options);
		if (!back.ok) throw new Error(back.detail);
		expect((await readSession({ cli: "claude", id: back.id }, options)).ok).toBe(true);

		const copied = await convertSession(source, { cli: "copilot" }, options);
		if (!copied.ok) throw new Error(copied.detail);
		expect(copied.id).toBe("imported");

		const cancel = new AbortController();
		const compacting = compactAbove({ id: "old", messageId: third }, { ...options, signal: cancel.signal });
		while (!existsSync(path.join(home, "started"))) await Bun.sleep(5);
		expect(readdirSync(project)).toHaveLength(2);
		cancel.abort();
		expect(await compacting).toMatchObject({ ok: false, reason: "cancelled" });
		expect(readdirSync(project)).toEqual(["old.jsonl"]);
		expect(readFileSync(path.join(project, "old.jsonl"), "utf8")).toBe(text);
		expect(readdirSync(temp)).toEqual([]);
		expect(await moveSession("claude", "old", elsewhere, options)).toMatchObject({
			ok: true,
			folder: elsewhere,
		});
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});

const MOVED_CLAUDE = `#!/bin/sh
echo "2.1.345 (Claude Code)"
`;

/** \`$HOME/at\` names the folder of its one session. \`ses_2\` has a subagent running. No import lands in \`$HOME/full\`. */
const MOVED_OPENCODE = `#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") case "$3" in
	*/active) echo '{"data":{"ses_3":{"type":"running"}}}' ;;
	*/ses_3) echo '{"data":{"id":"ses_3","parentID":"ses_2"}}' ;;
	*) [ -f "$HOME/at" ] || exit 1
		printf '{"data":{"id":"ses_1","time":{"updated":1},"location":{"directory":"%s"}}}' "$(cat "$HOME/at")" ;;
	esac ;;
"session export") echo '{"info":{"id":"ses_1"},"messages":[]}' ;;
"session delete") rm "$HOME/at" ;;
"session import") [ "$4" = "$HOME/full" ] || printf %s "$4" > "$HOME/at" ;;
esac
`;

/** Its second export of the session has no messages. */
const LOSSY_OPENCODE = `#!/bin/sh
case "$1 $2" in
"--version ") echo "opencode v2.4.3" ;;
"api get") case "$3" in
	*/active) echo '{"data":{}}' ;;
	*) [ -f "$HOME/at" ] || exit 1
		printf '{"data":{"id":"ses_1","time":{"updated":1},"location":{"directory":"%s"}}}' "$(cat "$HOME/at")" ;;
	esac ;;
"session export") if [ -f "$HOME/again" ]; then
		echo '{"info":{"id":"ses_1"},"messages":[]}'
	else
		echo 1 > "$HOME/again"
		echo '{"info":{"id":"ses_1"},"messages":[{"id":"m1"},{"id":"m2"}]}'
	fi ;;
"session delete") rm "$HOME/at" ;;
"session import") printf %s "$4" > "$HOME/at" ;;
esac
`;

it("moves a session to another folder under its id, and back when the folder does not take it", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-sessions-")));
	try {
		const below = (name: string) => path.join(home, name);
		const [bin, a, b, full] = [below("bin"), below("a"), below("b"), below("full")];
		const project = path.join(home, ".claude", "projects", a.replaceAll(/[^a-zA-Z0-9]/g, "-"));
		for (const folder of [bin, a, b, full, project]) mkdirSync(folder, { recursive: true });
		await writeFile(path.join(bin, "claude"), MOVED_CLAUDE, { mode: 0o755 });
		await writeFile(path.join(bin, "opencode"), MOVED_OPENCODE, { mode: 0o755 });
		await writeFile(path.join(project, "s1.jsonl"), `${JSON.stringify({ type: "user", cwd: a })}\n`);
		await writeFile(path.join(home, "at"), a);
		const options = { home, env: { PATH: `${bin}:/usr/bin:/bin` } };
		const folderOf = async (cli: "claude" | "opencode", id: string) =>
			(await findSession(cli, id, options))?.folder;

		const claude = { program: path.join(bin, "claude"), args: ["--resume", "s1"], cwd: b };
		expect(await moveSession("claude", "s1", b, options)).toMatchObject({ ok: true, folder: b, open: claude });
		expect(await folderOf("claude", "s1")).toBe(b);

		const openCode = { program: path.join(bin, "opencode"), args: ["--session", "ses_1", b], cwd: b };
		expect(await moveSession("opencode", "ses_1", b, options)).toMatchObject({ ok: true, open: openCode });
		expect(await folderOf("opencode", "ses_1")).toBe(b);

		expect(await moveSession("opencode", "ses_1", full, options)).toMatchObject({ ok: false, reason: "failed" });
		expect(await folderOf("opencode", "ses_1")).toBe(b);
		expect(await moveSession("opencode", "ses_2", a, options)).toMatchObject({ reason: "not_supported" });
		expect(await moveSession("opencode", "ses_1", path.join(home, "none"), options)).toMatchObject({
			reason: "not_found",
		});
		expect(await folderOf("opencode", "ses_1")).toBe(b);
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});

it("refuses a Copilot move whose workspace file names no folder, and leaves it as it was", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-copilot-")));
	try {
		const below = (name: string) => path.join(home, name);
		const [bin, b] = [below("bin"), below("b")];
		const store = path.join(home, ".copilot", "session-state", "c1");
		for (const folder of [bin, b, store]) mkdirSync(folder, { recursive: true });
		await writeFile(path.join(bin, "copilot"), COPILOT, { mode: 0o755 });
		await writeFile(path.join(store, "events.jsonl"), "");
		const workspace = path.join(store, "workspace.yaml");
		const text = "name: kept\n";
		await writeFile(workspace, text);
		const options = { home, env: { PATH: `${bin}:/usr/bin:/bin` } };
		expect(await moveSession("copilot", "c1", b, options)).toMatchObject({ ok: false, reason: "damaged" });
		expect(readFileSync(workspace, "utf8")).toBe(text);
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});

it("refuses a Claude Code move whose rows name no folder, and leaves the source as it was", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-claude-")));
	try {
		const below = (name: string) => path.join(home, name);
		const [bin, b] = [below("bin"), below("b")];
		const project = path.join(home, ".claude", "projects", "-x");
		for (const folder of [bin, b, project]) mkdirSync(folder, { recursive: true });
		await writeFile(path.join(bin, "claude"), MOVED_CLAUDE, { mode: 0o755 });
		const source = path.join(project, "s2.jsonl");
		const text = `${JSON.stringify({ type: "user", message: { role: "user", content: "x" }, uuid: "u1", sessionId: "s2" })}\n`;
		await writeFile(source, text);
		const options = { home, env: { PATH: `${bin}:/usr/bin:/bin` } };
		expect(await moveSession("claude", "s2", b, options)).toMatchObject({ ok: false, reason: "damaged" });
		expect(readFileSync(source, "utf8")).toBe(text);
		expect(readdirSync(project)).toEqual(["s2.jsonl"]);
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});

it("puts a session back when OpenCode's re-export lost messages", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-opencode-")));
	try {
		const below = (name: string) => path.join(home, name);
		const [bin, a, b] = [below("bin"), below("a"), below("b")];
		for (const folder of [bin, a, b]) mkdirSync(folder, { recursive: true });
		await writeFile(path.join(bin, "opencode"), LOSSY_OPENCODE, { mode: 0o755 });
		await writeFile(path.join(home, "at"), a);
		const options = { home, env: { PATH: `${bin}:/usr/bin:/bin` } };
		expect(await moveSession("opencode", "ses_1", b, options)).toMatchObject({ ok: false, reason: "failed" });
		expect((await findSession("opencode", "ses_1", options))?.folder).toBe(a);
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});
