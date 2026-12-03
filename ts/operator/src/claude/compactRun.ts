// `/compact`, run by the CLI.

import { spawn } from "node:child_process";
import type { Readable } from "node:stream";
import { numberText } from "@nyaaai/contract/number";
import { Scrubber, scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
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
/** Its blank end is trimmed. */
const HELD_CHARS = 1 << 16;
/** A process apart may hold the pipes. */
const DRAIN_MS = 1000;

/** Nothing of the person's setup but the login. */
const PLAIN = ["--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--tools", ""];

////////////////////////////////
//  Functions & Helpers

function newestOf(stream: Readable, scrubber: Scrubber): () => string {
	let held = "";
	stream.setEncoding("utf8");
	stream.on("data", (chunk: string) => {
		held = tailOf(held + scrubber.push(chunk), HELD_CHARS);
	});
	return () => held + scrubber.end();
}

/** Runs `/compact` on a session; settles once the CLI and its children are gone. */
export async function runCompact(options: CompactRunOptions): Promise<CompactRun> {
	const { cli, sessionId, cwd, model, timeoutMs = COMPACT_WAIT_MS, secrets = [] } = options;
	const args = ["--print", ...PLAIN, ...(model === undefined ? [] : ["--model", model]), "--resume", sessionId];
	// Detached: its children share its group.
	const child = spawn(cli, args, { cwd, detached: true, stdio: ["pipe", "pipe", "pipe"] });
	const spellings = secrets.flatMap((secret) => secretSpellings(secret));
	const pipes = [child.stderr, child.stdout];
	const printed = pipes.map((pipe) => newestOf(pipe, new Scrubber(spellings)));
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
	let cancelDrain = () => {};
	child.once("exit", () => {
		endAll();
		cancelDrain = systemScheduler.schedule(DRAIN_MS, () => {
			for (const pipe of pipes) pipe.destroy();
		});
	});
	// It may exit unread.
	child.stdin.on("error", () => {});
	child.stdin.end("/compact");
	const { code, error } = await ended;
	cancel();
	cancelDrain();

	const notes = [
		scrubSpellings(error ?? "", spellings),
		late ? `It was stopped after ${numberText(timeoutMs / 1000)} seconds.` : "",
	];
	const said = [...printed.map((read) => read()), ...notes].filter((text) => text !== "");
	return { ok: code === 0, said: trimText(tailOf(trimText(said.join("\n")), SAID_CHARS)) };
}
