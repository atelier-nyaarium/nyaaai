// A child contained by a Windows Job Object.

import { type ChildProcess, type SpawnOptions, spawn } from "node:child_process";
import type { Duplex } from "node:stream";
import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { systemScheduler } from "@nyaaai/contract/time";
import { type Exit, ended, type Launched, type LaunchSpec, unstarted } from "./spawn";
import type { Sink } from "./spool";

////////////////////////////////
//  Interfaces & Types

/** One launch the launcher performs. */
export interface ContainedLaunch {
	program: string;
	args: string[];
	cwd: string;
	env: Record<string, string>;
	verbatim: boolean;
}

/** What the launcher says over fd 4. */
export type LauncherStatus =
	| { type: "ready" }
	| { type: "started" }
	| { type: "unavailable"; reason: string }
	| { type: "failed"; message: string }
	| { type: "exit"; code: number | null; signal: string | null };

/** Where the launcher runs. */
export interface ContainedRuntime {
	bun: string;
	launcher: string;
}

export interface ContainedPorts {
	spawn?: (command: string, args: readonly string[], options: SpawnOptions) => ChildProcess;
	startMs?: number;
}

////////////////////////////////
//  Constants

/** Output a process outside the job holds open. */
const DRAIN_MS = 2_000;

/** Time for the launcher to start the child. */
const START_MS = 10_000;

const LF = 0x0a;

////////////////////////////////
//  Functions & Helpers

function statusOf(value: unknown): LauncherStatus | undefined {
	if (typeof value !== "object" || value === null) return undefined;
	const held = value as { type?: unknown; reason?: unknown; message?: unknown; code?: unknown; signal?: unknown };
	if (held.type === "ready" || held.type === "started") return { type: held.type };
	if (held.type === "unavailable" && typeof held.reason === "string")
		return { type: "unavailable", reason: held.reason };
	if (held.type === "failed" && typeof held.message === "string") return { type: "failed", message: held.message };
	if (held.type === "exit" && (held.code === null || typeof held.code === "number")) {
		const signal = held.signal;
		if (signal === null || typeof signal === "string") return { type: "exit", code: held.code, signal };
	}
	return undefined;
}

/** Lines of a byte stream, split on LF. */
function lineReader(read: (line: string) => void): { push(chunk: Uint8Array): void } {
	let held = Buffer.alloc(0);
	return {
		push(chunk) {
			held = held.length === 0 ? Buffer.from(chunk) : Buffer.concat([held, chunk]);
			let at = held.indexOf(LF);
			while (at !== -1) {
				const line = held.subarray(0, at).toString("utf8");
				held = held.subarray(at + 1);
				read(line);
				at = held.indexOf(LF);
			}
		},
	};
}

////////////////////////////////
//  Functions

/** A child in a job that ends with the launcher. */
export async function launchContained(
	spec: LaunchSpec,
	runtime: ContainedRuntime | undefined,
	ports: ContainedPorts = {},
): Promise<Launched> {
	if (runtime === undefined) return unstarted({ unstarted: "uncontained" });
	const spawnProcess = ports.spawn ?? spawn;
	const startMs = ports.startMs ?? START_MS;
	let launcher: ChildProcess;
	try {
		launcher = spawnProcess(runtime.bun, [runtime.launcher], {
			cwd: spec.cwd,
			env: { ...spec.env },
			windowsHide: true,
			stdio: [spec.stdin === "none" ? "ignore" : "pipe", "pipe", "pipe", "pipe", "pipe"],
		});
	} catch {
		return unstarted({ unstarted: "uncontained" });
	}
	const control = launcher.stdio[3] as Duplex | undefined;
	const status = launcher.stdio[4] as Duplex | undefined;
	if (control === undefined || control === null || status === undefined || status === null) {
		launcher.kill();
		return unstarted({ unstarted: "uncontained" });
	}
	const launch: ContainedLaunch = {
		program: spec.program,
		args: [...spec.args],
		cwd: spec.cwd,
		env: { ...spec.env },
		verbatim: spec.verbatim === true,
	};
	const sink: Sink | undefined = spec.sink;
	// It may exit unread.
	launcher.stdin?.on("error", () => {});
	return new Promise<Launched>((resolve) => {
		let done = false;
		let begun = false;
		let over = false;
		let settled = false;
		let frame: Exit | undefined;
		let resolveExited: (exit: Exit) => void = () => {};
		const exited = new Promise<Exit>((settle) => {
			resolveExited = settle;
		});
		let cancelStart = (): void => {};
		let cancelDrain = (): void => {};

		const settleExit = (exit: Exit): void => {
			if (settled) return;
			settled = true;
			cancelDrain();
			sink?.finish("out");
			sink?.finish("err");
			resolveExited(exit);
		};
		const drop = (): void => {
			control.destroy();
			status.destroy();
		};
		const kill = (): void => {
			if (!over) launcher.kill();
		};
		const drain = (): void => {
			cancelDrain = systemScheduler.schedule(DRAIN_MS, () => {
				launcher.stdout?.destroy();
				launcher.stderr?.destroy();
			});
		};
		const unstart = (exit: Exit): void => {
			if (done) return;
			done = true;
			cancelStart();
			drop();
			kill();
			resolve(unstarted(exit));
		};
		const begin = (): void => {
			if (done) return;
			done = true;
			begun = true;
			cancelStart();
			const out = launcher.stdout;
			const err = launcher.stderr;
			if (sink === undefined) {
				out?.resume();
				err?.resume();
			} else {
				out?.on("data", (chunk: Uint8Array) => sink.push("out", chunk));
				err?.on("data", (chunk: Uint8Array) => sink.push("err", chunk));
			}
			resolve({
				get pid() {
					return launcher.pid;
				},
				exited,
				write(data) {
					const input = launcher.stdin;
					if (over || input === null || input.destroyed || input.writableEnded) return false;
					input.write(data);
					return true;
				},
				closeInput() {
					launcher.stdin?.end();
				},
				signal() {
					if (over) return;
					drop();
					kill();
				},
			});
		};

		const reader = lineReader((line) => {
			const state = statusOf(parseJson(line));
			if (state === undefined || state.type === "ready") return;
			if (state.type === "started") {
				begin();
				return;
			}
			if (state.type === "unavailable") {
				unstart({ unstarted: "uncontained" });
				return;
			}
			if (state.type === "failed") {
				unstart({ unstarted: "failed", message: state.message });
				return;
			}
			frame = ended(state.code, state.signal as NodeJS.Signals | null);
		});
		status.on("data", (chunk: Uint8Array) => reader.push(chunk));
		const lost = (): void => {
			if (!begun) {
				unstart({ unstarted: "uncontained" });
				return;
			}
			if (!over) {
				drop();
				kill();
			}
		};
		status.on("end", lost);
		status.on("error", lost);
		control.on("end", (): void => {
			if (!begun) unstart({ unstarted: "uncontained" });
		});
		control.on("error", (): void => {
			if (!begun) unstart({ unstarted: "uncontained" });
		});
		launcher.on("spawn", () => {
			if (done) return;
			control.write(`${stringifyJson(launch)}\n`);
		});
		launcher.on("error", () => {
			if (!begun) unstart({ unstarted: "uncontained" });
		});
		launcher.on("exit", () => {
			if (over) return;
			over = true;
			drain();
		});
		launcher.on("close", (code, name) => {
			if (!begun) {
				unstart({ unstarted: "uncontained" });
				return;
			}
			if (!over) {
				over = true;
				drain();
			}
			setImmediate(() => settleExit(frame ?? ended(code, name)));
		});
		cancelStart = systemScheduler.schedule(startMs, () => unstart({ unstarted: "uncontained" }));
	});
}
