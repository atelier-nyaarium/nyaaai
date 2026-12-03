// One run of an agent CLI.

import { spawn } from "node:child_process";
import { type FileHandle, mkdtemp, open, readFile, rm } from "node:fs/promises";
import path from "node:path";
import { numberText } from "@nyaaai/contract/number";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import { tailOf, trimText } from "@nyaaai/contract/text";
import { systemScheduler } from "@nyaaai/contract/time";

////////////////////////////////
//  Interfaces & Types

export type Env = Readonly<Record<string, string | undefined>>;

export interface CliRunOptions {
	program: string;
	/** Takes the path that holds `text`. */
	args: (held: string) => readonly string[];
	cwd: string;
	/** The CLI's whole environment. */
	env: Env;
	/** Held in a private file. */
	text?: string;
	/** Its standard input. */
	input?: string;
	/** No deadline unless finite and above zero. */
	timeoutMs: number;
	signal?: AbortSignal;
}

export interface CliRan {
	ok: boolean;
	out: string;
	err: string;
	/** Why it did not end by itself. */
	note: string;
}

type Ended = Pick<CliRan, "ok" | "note">;

////////////////////////////////
//  Constants

const SAID_CHARS = 2000;

////////////////////////////////
//  Functions & Helpers

/** A new file, whole or gone. */
export async function writePrivate(file: string, text: string, signal?: AbortSignal): Promise<void> {
	const held = await open(file, "wx", 0o600);
	try {
		await held.writeFile(text);
		signal?.throwIfAborted();
	} catch (error) {
		await rm(file, { force: true });
		throw error;
	} finally {
		await held.close();
	}
}

/** Settles once the CLI and its children are gone. */
function ended(options: CliRunOptions, args: readonly string[], files: FileHandle[]): Promise<Ended> {
	const { program, cwd, env, input, timeoutMs, signal } = options;
	const [out, err] = files.map((file) => file.fd);
	// Detached: its children share its group.
	const child = spawn(program, args, { cwd, env, detached: true, stdio: ["pipe", out, err] });
	const endAll = () => {
		try {
			if (child.pid !== undefined) process.kill(-child.pid, "SIGKILL");
		} catch {
			child.kill("SIGKILL");
		}
	};

	let late = false;
	const stopLate = () => {
		late = true;
		endAll();
	};
	const timed = Number.isFinite(timeoutMs) && timeoutMs > 0;
	const cancel = timed ? systemScheduler.schedule(timeoutMs, stopLate) : undefined;
	signal?.addEventListener("abort", endAll, { once: true });
	// It may exit unread.
	child.stdin?.on("error", () => {});
	child.stdin?.end(input ?? "");
	const exit = new Promise<Ended>((resolve) => {
		child.once("error", (error) => resolve({ ok: false, note: error.message }));
		child.once("exit", (code) => {
			endAll();
			const note = late ? `It was stopped after ${numberText(timeoutMs / 1000)} seconds.` : "";
			resolve({ ok: code === 0, note });
		});
	});
	return exit.finally(() => {
		cancel?.();
		signal?.removeEventListener("abort", endAll);
	});
}

/** Output goes to private files: a process apart may hold a pipe. Rejects when cancelled. */
export async function runCli(options: CliRunOptions): Promise<CliRan> {
	const { args, env, text, signal } = options;
	signal?.throwIfAborted();
	const folder = await mkdtemp(path.join(env["TMPDIR"] ?? env["TEMP"] ?? "/tmp", "nyaaai-"));
	const files: FileHandle[] = [];
	try {
		const held = path.join(folder, "held");
		if (text !== undefined) await writePrivate(held, text, signal);
		const [out, err] = [path.join(folder, "out"), path.join(folder, "err")];
		for (const file of [out, err]) files.push(await open(file, "wx", 0o600));
		signal?.throwIfAborted();
		const end = await ended(options, args(held), files);
		// What it finished stands.
		if (!end.ok) signal?.throwIfAborted();
		return { ...end, out: await readFile(out, "utf8"), err: await readFile(err, "utf8") };
	} finally {
		for (const file of files) await file.close();
		await rm(folder, { recursive: true, force: true });
	}
}

/** The end of what it printed, scrubbed. */
export function saidBy({ err, out, note }: CliRan, secrets: readonly string[]): string {
	const said = [err, out, note].filter((text) => text !== "").join("\n");
	const spellings = secrets.flatMap((secret) => secretSpellings(secret));
	return trimText(tailOf(trimText(scrubSpellings(said, spellings)), SAID_CHARS));
}
