// One run of an agent CLI.

import { mkdtemp, open, rename, rm } from "node:fs/promises";
import path from "node:path";
import { numberText } from "@nyaaai/contract/number";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import { tailOf, trimText } from "@nyaaai/contract/text";
import { systemScheduler } from "@nyaaai/contract/time";
import { launch } from "@nyaaai/process/spawn";
import type { Sink, Stream } from "@nyaaai/process/spool";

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
const REPLACING = ".replacing";

////////////////////////////////
//  Classes

/** Each stream's bytes, whole. */
class Collected implements Sink {
	private readonly chunks: Record<Stream, Uint8Array[]> = { out: [], err: [] };

	push(stream: Stream, bytes: Uint8Array): void {
		this.chunks[stream].push(bytes.slice());
	}

	finish(): void {}

	text(stream: Stream): string {
		// A byte order mark stays, as a file read keeps it.
		const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
		const parts = this.chunks[stream].map((bytes) => decoder.decode(bytes, { stream: true }));
		return parts.join("") + decoder.decode();
	}
}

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

/** A file's text, whole or as it was: written beside it, then renamed over it. */
export async function replaceFile(file: string, text: string, signal?: AbortSignal): Promise<void> {
	const beside = `${file}${REPLACING}`;
	await rm(beside, { force: true });
	await writePrivate(beside, text, signal);
	try {
		await rename(beside, file);
	} catch (error) {
		await rm(beside, { force: true });
		throw error;
	}
}

function defined(env: Env): Record<string, string> {
	const whole: Record<string, string> = {};
	for (const [name, value] of Object.entries(env)) if (value !== undefined) whole[name] = value;
	return whole;
}

/** Settles once the CLI and its group are gone. */
async function ended(options: CliRunOptions, args: readonly string[], sink: Sink): Promise<Ended> {
	const { program, cwd, env, input, timeoutMs, signal } = options;
	const child = launch({
		program,
		args,
		cwd,
		env: defined(env),
		stdin: "pipe",
		// Windows holds a tree only through the consumer's launcher.
		lifeline: process.platform !== "win32",
		sink,
	});
	const endAll = () => child.signal("kill");
	let late = false;
	const timed = Number.isFinite(timeoutMs) && timeoutMs > 0;
	const cancel = timed
		? systemScheduler.schedule(timeoutMs, () => {
				late = true;
				endAll();
			})
		: undefined;
	signal?.addEventListener("abort", endAll, { once: true });
	child.write(input ?? "");
	child.closeInput();
	try {
		const exit = await child.exited;
		if ("unstarted" in exit) return { ok: false, note: exit.unstarted === "failed" ? exit.message : "" };
		const note = late ? `It was stopped after ${numberText(timeoutMs / 1000)} seconds.` : "";
		return { ok: exit.code === 0, note };
	} finally {
		cancel?.();
		signal?.removeEventListener("abort", endAll);
	}
}

////////////////////////////////
//  Functions

/** Rejects when cancelled. */
export async function runCli(options: CliRunOptions): Promise<CliRan> {
	const { args, env, text, signal } = options;
	signal?.throwIfAborted();
	const folder = await mkdtemp(path.join(env["TMPDIR"] ?? env["TEMP"] ?? "/tmp", "nyaaai-"));
	try {
		const held = path.join(folder, "held");
		if (text !== undefined) await writePrivate(held, text, signal);
		signal?.throwIfAborted();
		const output = new Collected();
		const end = await ended(options, args(held), output);
		// What it finished stands.
		if (!end.ok) signal?.throwIfAborted();
		return { ...end, out: output.text("out"), err: output.text("err") };
	} finally {
		await rm(folder, { recursive: true, force: true });
	}
}

/** The end of what it printed, scrubbed. */
export function saidBy({ err, out, note }: CliRan, secrets: readonly string[]): string {
	const said = [err, out, note].filter((text) => text !== "").join("\n");
	const spellings = secrets.flatMap((secret) => secretSpellings(secret));
	return trimText(tailOf(trimText(scrubSpellings(said, spellings)), SAID_CHARS));
}
