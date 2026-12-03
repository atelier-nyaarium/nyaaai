// `/compact`, run by the CLI.

import { spawn } from "node:child_process";
import type { Readable } from "node:stream";
import { numberText } from "@nyaaai/contract/number";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import { tailOf, trimText } from "@nyaaai/contract/text";
import { systemScheduler } from "@nyaaai/contract/time";
import type { CompactRun } from "./sessionSummary";

////////////////////////////////
//  Interfaces & Types

export interface CompactRunOptions {
	/** The `claude` executable. */
	cli: string;
	sessionId: string;
	/** The folder the session's rows name. */
	cwd: string;
	model?: string;
	/** Ten minutes when absent. */
	timeoutMs?: number;
	/** Scrubbed from what the CLI printed. */
	secrets?: readonly string[];
}

////////////////////////////////
//  Constants

const COMPACT_WAIT_MS = 600_000;
const SAID_CHARS = 2000;
/** Enough to scrub before the cut. */
const HELD_CHARS = 1 << 16;

/** Nothing of the person's setup but the login. */
const PLAIN = ["--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--tools", ""];

////////////////////////////////
//  Functions & Helpers

function newestOf(stream: Readable): () => string {
	let held = "";
	stream.setEncoding("utf8");
	stream.on("data", (chunk: string) => {
		held = tailOf(held + chunk, HELD_CHARS);
	});
	return () => held;
}

/** Runs `/compact` on a session; settles once the CLI and its children are gone. */
export async function runCompact(options: CompactRunOptions): Promise<CompactRun> {
	const { cli, sessionId, cwd, model, timeoutMs = COMPACT_WAIT_MS, secrets = [] } = options;
	const args = ["--print", ...PLAIN, ...(model === undefined ? [] : ["--model", model]), "--resume", sessionId];
	// Detached: its children share its group.
	const child = spawn(cli, args, { cwd, detached: true, stdio: ["pipe", "pipe", "pipe"] });
	const printed = [newestOf(child.stderr), newestOf(child.stdout)];
	const endAll = () => {
		try {
			if (child.pid !== undefined) process.kill(-child.pid, "SIGKILL");
		} catch {
			child.kill("SIGKILL");
		}
	};

	let late = false;
	const cancel = systemScheduler.schedule(timeoutMs, () => {
		late = true;
		endAll();
	});
	const ended = new Promise<{ code: number | null; error?: string }>((resolve) => {
		child.once("error", (error) => resolve({ code: null, error: error.message }));
		child.once("close", (code) => resolve({ code }));
	});
	child.once("exit", endAll);
	// It may exit unread.
	child.stdin.on("error", () => {});
	child.stdin.end("/compact");
	const { code, error } = await ended;
	cancel();

	const notes = [error, late ? `It was stopped after ${numberText(timeoutMs / 1000)} seconds.` : undefined];
	const said = [...printed.map((read) => read()), ...notes].filter((text) => text !== undefined && text !== "");
	const spellings = secrets.flatMap((secret) => secretSpellings(secret));
	return { ok: code === 0, said: trimText(tailOf(scrubSpellings(trimText(said.join("\n")), spellings), SAID_CHARS)) };
}
