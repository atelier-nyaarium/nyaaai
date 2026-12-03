import { describe, expect, it } from "bun:test";
import { mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { runCompact } from "../compactRun";

/** Its model names what it does. */
const STAND_IN = `#!/bin/sh
printf '%s\\n' "$PWD" "$@" > call.txt
cat >> call.txt
case "$*" in
*leaves-a-child*) sleep 30 & exit 0 ;;
*hangs*) echo started; sleep 30 & wait ;;
*waits*) sleep 0.1; exit 0 ;;
*goes-blank*) printf 'fake-secret-0123456789%65526s' ''; exit 1 ;;
esac
printf 'x%.0s' $(seq 3000)
echo " fake-secret-0123456789: usage limit reached"
exit 1
`;

describe("compact run", () => {
	it("hands the CLI its command, says how it ended, and leaves nothing running", async () => {
		const cwd = realpathSync(mkdtempSync(path.join(tmpdir(), "nyaaai-compact-run-")));
		try {
			const cli = path.join(cwd, "claude");
			writeFileSync(cli, STAND_IN, { mode: 0o755 });
			const options = { cli, sessionId: "s-1", cwd };
			const secrets = ["fake-secret-0123456789"];

			// What is held would begin inside it.
			expect((await runCompact({ ...options, secrets, model: "goes-blank" })).said).toBe("[key]");

			const failed = await runCompact({ ...options, secrets });
			expect(failed.ok).toBe(false);
			expect(failed.said).toHaveLength(2000);
			expect(failed.said).toEndWith("x [key]: usage limit reached");
			const call = readFileSync(path.join(cwd, "call.txt"), "utf8").split("\n");
			expect(call[0]).toBe(cwd);
			expect(call.slice(-3)).toEqual(["--resume", "s-1", "/compact"]);

			// A live child would hold its output open.
			expect(await runCompact({ ...options, model: "leaves-a-child" })).toEqual({ ok: true, said: "" });
			const late = await runCompact({ ...options, model: "hangs", timeoutMs: 500 });
			expect(late.ok).toBe(false);
			expect(late.said).toStartWith("started");
			for (const timeoutMs of [Number.POSITIVE_INFINITY, Number.NaN, -1, 0])
				expect((await runCompact({ ...options, model: "waits", timeoutMs })).ok).toBe(true);

			expect((await runCompact({ ...options, cli: path.join(cwd, "missing") })).ok).toBe(false);
		} finally {
			rmSync(cwd, { recursive: true, force: true });
		}
	});
});
