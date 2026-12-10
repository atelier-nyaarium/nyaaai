// One child process, signalled as a group.

import { type ChildProcess, spawn } from "node:child_process";
import { constants } from "node:os";
import { jsString } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import { systemScheduler } from "@nyaaai/contract/time";
import type { Sink } from "./spool";

////////////////////////////////
//  Interfaces & Types

export type Exit =
	| { code: number | null; signal: number | null }
	/** It never ran. */
	| { unstarted: "failed"; message: string }
	/** Nothing would end it with this process. */
	| { unstarted: "uncontained" };

export interface LaunchSpec {
	program: string;
	args: readonly string[];
	cwd: string;
	/** The child's whole environment. */
	env: Readonly<Record<string, string>>;
	stdin: "pipe" | "none";
	/** The group dies with this process, however it dies. POSIX only. */
	lifeline?: boolean;
	/** Unread output is discarded. */
	sink?: Sink;
	/** Arguments reach Windows as written. */
	verbatim?: true;
}

export interface Launched {
	readonly pid: number | undefined;
	/** After the exit and the end of its output. */
	readonly exited: Promise<Exit>;
	/** False once input closed or the child exited. */
	write(data: string | Uint8Array): boolean;
	closeInput(): void;
	/** Reaches the whole group; nothing after the exit. */
	signal(how: "term" | "kill"): void;
}

////////////////////////////////
//  Constants

/** Output a process outside the group holds open. */
const DRAIN_MS = 2_000;

/** Stdin is this process's pipe: at its end the group named by `$1` is killed. */
const WATCH = `trap '' INT TERM HUP QUIT; read -r _; kill -s KILL -- "-$1"`;

////////////////////////////////
//  Functions & Helpers

/** A launch that never started. */
export const unstarted = (exit: Exit): Launched => ({
	pid: undefined,
	exited: Promise.resolve(exit),
	write: () => false,
	closeInput: () => {},
	signal: () => {},
});

/** Windows kills the tree whatever `how` says. */
export function signalGroup(pid: number, how: "term" | "kill", windows: boolean): void {
	if (windows) {
		// No graceful request reaches a console tree.
		const killer = spawn("taskkill", ["/pid", numberText(pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
		killer.on("error", () => {});
		killer.unref();
		return;
	}
	try {
		process.kill(-pid, how === "term" ? "SIGTERM" : "SIGKILL");
	} catch {
		// Group already gone.
	}
}

/** A child of this process, so it is reaped here. */
function watch(pid: number): ChildProcess | undefined {
	const watcher = spawn("/bin/sh", ["-c", WATCH, "sh", numberText(pid)], { stdio: ["pipe", "ignore", "ignore"] });
	watcher.on("error", () => {});
	watcher.stdin?.on("error", () => {});
	return watcher.pid === undefined ? undefined : watcher;
}

/** A close's code and signal as an exit. */
export const ended = (code: number | null, name: NodeJS.Signals | null): Exit => ({
	code,
	signal: name === null ? null : (constants.signals[name] ?? null),
});

////////////////////////////////
//  Functions

/** The child leads its own group. That group ends with it. */
export function launch(spec: LaunchSpec): Launched {
	const { cwd, env, sink } = spec;
	const windows = process.platform === "win32";
	if (spec.lifeline === true && windows) return unstarted({ unstarted: "uncontained" });
	let child: ChildProcess;
	try {
		child = spawn(spec.program, [...spec.args], {
			cwd,
			env: { ...env },
			detached: !windows,
			windowsHide: true,
			windowsVerbatimArguments: spec.verbatim === true,
			stdio: [spec.stdin === "none" ? "ignore" : "pipe", "pipe", "pipe"],
		});
	} catch (error) {
		return unstarted({ unstarted: "failed", message: error instanceof Error ? error.message : jsString(error) });
	}
	const watcher = spec.lifeline === true && child.pid !== undefined ? watch(child.pid) : undefined;
	if (spec.lifeline === true && child.pid !== undefined && watcher === undefined) {
		child.on("error", () => {});
		signalGroup(child.pid, "kill", windows);
		return unstarted({ unstarted: "failed", message: "No lifeline." });
	}

	let over = false;
	// It may exit unread.
	child.stdin?.on("error", () => {});
	if (sink === undefined) {
		child.stdout?.resume();
		child.stderr?.resume();
	} else {
		child.stdout?.on("data", (chunk: Uint8Array) => sink.push("out", chunk));
		child.stderr?.on("data", (chunk: Uint8Array) => sink.push("err", chunk));
	}

	const exited = new Promise<Exit>((resolve) => {
		let exit: Exit | undefined;
		let settled = false;
		let cancelDrain = () => {};
		const settle = (last: Exit) => {
			if (settled) return;
			settled = true;
			over = true;
			cancelDrain();
			sink?.finish("out");
			sink?.finish("err");
			resolve(last);
		};
		child.once("error", (error) => {
			if (child.pid === undefined) settle({ unstarted: "failed", message: error.message });
		});
		child.once("exit", (code, name) => {
			// The rest of its group.
			if (!windows && child.pid !== undefined) signalGroup(child.pid, "kill", windows);
			over = true;
			exit = ended(code, name);
			watcher?.kill("SIGKILL");
			cancelDrain = systemScheduler.schedule(DRAIN_MS, () => {
				child.stdout?.destroy();
				child.stderr?.destroy();
			});
		});
		child.once("close", (code, name) => settle(exit ?? ended(code, name)));
	});

	return {
		get pid() {
			return child.pid;
		},
		exited,
		write(data) {
			const input = child.stdin;
			if (over || input === null || input.destroyed || input.writableEnded) return false;
			input.write(data);
			return true;
		},
		closeInput() {
			child.stdin?.end();
		},
		signal(how) {
			if (!over && child.pid !== undefined) signalGroup(child.pid, how, windows);
		},
	};
}

/** `term`, then `kill` after the grace period. */
export async function stop(child: Launched, graceMs: number): Promise<Exit> {
	child.signal("term");
	const cancel = systemScheduler.schedule(graceMs, () => child.signal("kill"));
	try {
		return await child.exited;
	} finally {
		cancel();
	}
}
