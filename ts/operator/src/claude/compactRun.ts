// `/compact`, run by the CLI.

import { type Env, runCli, saidBy } from "../cliRun";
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
	/** This process's own when absent. */
	env?: Env;
	/** Rejects once the CLI is gone. */
	signal?: AbortSignal;
}

////////////////////////////////
//  Constants

const COMPACT_WAIT_MS = 600_000;

/** Nothing of the person's setup but the login. */
const PLAIN = ["--safe-mode", "--setting-sources", "", "--strict-mcp-config", "--tools", ""];

////////////////////////////////
//  Functions & Helpers

/** Runs `/compact` on a session; settles once the CLI and its children are gone. */
export async function runCompact(options: CompactRunOptions): Promise<CompactRun> {
	const { cli, sessionId, cwd, model, secrets = [], signal } = options;
	const args = ["--print", ...PLAIN, ...(model === undefined ? [] : ["--model", model]), "--resume", sessionId];
	const ran = await runCli({
		program: cli,
		args: () => args,
		cwd,
		env: options.env ?? process.env,
		input: "/compact",
		timeoutMs: options.timeoutMs ?? COMPACT_WAIT_MS,
		...(signal ? { signal } : {}),
	});
	return { ok: ran.ok, said: saidBy(ran, secrets) };
}
