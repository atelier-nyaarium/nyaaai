import { expect, it } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { compactedSession } from "@nyaaai/testkit/claudeSession";
import { compactAbove, listSessions, moveSession, readSession } from "../sessions";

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
echo 0.0.1
`;

it("lists sessions, moves one, and leaves nothing of a cancelled compaction", async () => {
	const home = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-sessions-")));
	try {
		const [bin, work, temp] = [path.join(home, "bin"), path.join(home, "work"), path.join(home, "temp")];
		const project = path.join(home, ".claude", "projects", "-work");
		for (const folder of [bin, work, temp, project]) mkdirSync(folder, { recursive: true });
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

		const moved = await moveSession(source, { cli: "opencode" }, options);
		if (!moved.ok) throw new Error(moved.detail);
		const { info } = JSON.parse(readFileSync(path.join(home, "imported.json"), "utf8"));
		expect(moved.id).toBe(info.id);
		const program = path.join(bin, "opencode");
		expect(moved.open).toEqual({ program, args: ["--session", info.id, work], cwd: work });

		const back = await moveSession(source, { cli: "claude" }, options);
		if (!back.ok) throw new Error(back.detail);
		expect((await readSession({ cli: "claude", id: back.id }, options)).ok).toBe(true);

		const unproven = await moveSession(source, { cli: "copilot" }, options);
		expect(unproven).toMatchObject({ ok: false, reason: "unproven_version", handoff: {} });

		const cancel = new AbortController();
		const compacting = compactAbove({ id: "old", messageId: third }, { ...options, signal: cancel.signal });
		while (!existsSync(path.join(home, "started"))) await Bun.sleep(5);
		expect(readdirSync(project)).toHaveLength(2);
		cancel.abort();
		expect(await compacting).toMatchObject({ ok: false, reason: "cancelled" });
		expect(readdirSync(project)).toEqual(["old.jsonl"]);
		expect(readFileSync(path.join(project, "old.jsonl"), "utf8")).toBe(text);
		expect(readdirSync(temp)).toEqual([]);
	} finally {
		rmSync(home, { recursive: true, force: true });
	}
});
