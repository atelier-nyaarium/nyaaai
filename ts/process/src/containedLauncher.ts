// The Windows job launcher a contained child runs through.

import { dlopen, type Pointer, ptr } from "bun:ffi";
import { type ChildProcess, spawn } from "node:child_process";
import { createReadStream, createWriteStream, type ReadStream, type WriteStream } from "node:fs";
import { jsString, parseJson, stringifyJson } from "@nyaaai/contract/json";
import type { ContainedLaunch, LauncherStatus } from "./contained";

////////////////////////////////
//  Interfaces & Types

export interface JobControl {
	receive(): Promise<ContainedLaunch | undefined>;
	onClose(listener: () => void): void;
	write(status: LauncherStatus): Promise<void>;
}

export type JobHandle = Pointer | bigint;

export interface JobApi {
	create(): JobHandle;
	setKillOnClose(job: JobHandle): void;
	assignSelf(job: JobHandle): void;
	terminate(job: JobHandle, code: number): void;
	close(job: JobHandle): void;
}

export type JobChild = Pick<ChildProcess, "once">;

export type JobSpawner = (spec: ContainedLaunch) => JobChild;

////////////////////////////////
//  Constants

const EXTENDED_LIMIT_INFORMATION = 9;
const KILL_ON_JOB_CLOSE = 0x2000;
const EXTENDED_INFO_BYTES = 144;
const LIMIT_FLAGS_OFFSET = 16;

/** A launch line larger than this is no launch. */
const MAX_LAUNCH_BYTES = 4 * 1024 * 1024;

////////////////////////////////
//  Functions & Helpers

const messageOf = (error: unknown): string => (error instanceof Error ? error.message : jsString(error));

export function nativeJobApi(): JobApi {
	const kernel32 = dlopen("kernel32.dll", {
		CreateJobObjectW: { args: ["ptr", "ptr"], returns: "ptr" },
		SetInformationJobObject: { args: ["ptr", "u32", "ptr", "u32"], returns: "i32" },
		AssignProcessToJobObject: { args: ["ptr", "ptr"], returns: "i32" },
		GetCurrentProcess: { args: [], returns: "ptr" },
		TerminateJobObject: { args: ["ptr", "u32"], returns: "i32" },
		CloseHandle: { args: ["ptr"], returns: "i32" },
	});
	return {
		create() {
			const job = kernel32.symbols.CreateJobObjectW(null, null);
			if (job === null) throw new Error("CreateJobObjectW failed");
			return job;
		},
		setKillOnClose(job) {
			const info = new Uint8Array(EXTENDED_INFO_BYTES);
			new DataView(info.buffer).setUint32(LIMIT_FLAGS_OFFSET, KILL_ON_JOB_CLOSE, true);
			if (
				kernel32.symbols.SetInformationJobObject(
					job,
					EXTENDED_LIMIT_INFORMATION,
					ptr(info),
					info.byteLength,
				) === 0
			)
				throw new Error("SetInformationJobObject failed");
		},
		assignSelf(job) {
			if (kernel32.symbols.AssignProcessToJobObject(job, kernel32.symbols.GetCurrentProcess()) === 0)
				throw new Error("AssignProcessToJobObject failed");
		},
		terminate(job, code) {
			kernel32.symbols.TerminateJobObject(job, code >>> 0);
		},
		close(job) {
			kernel32.symbols.CloseHandle(job);
		},
	};
}

function validLaunch(value: unknown): value is ContainedLaunch {
	if (typeof value !== "object" || value === null || Array.isArray(value)) return false;
	const spec = value as Partial<ContainedLaunch>;
	return (
		typeof spec.program === "string" &&
		Array.isArray(spec.args) &&
		spec.args.every((arg) => typeof arg === "string") &&
		typeof spec.cwd === "string" &&
		typeof spec.env === "object" &&
		spec.env !== null &&
		!Array.isArray(spec.env) &&
		Object.values(spec.env).every((entry) => typeof entry === "string") &&
		typeof spec.verbatim === "boolean"
	);
}

export async function runJobLauncher(control: JobControl, api: JobApi, start: JobSpawner): Promise<void> {
	let writes = Promise.resolve();
	const write = (status: LauncherStatus): Promise<void> => {
		const pending = writes.then(() => control.write(status));
		writes = pending;
		return pending;
	};
	let disconnected = false;
	control.onClose(() => {
		disconnected = true;
	});
	const spec = await control.receive();
	if (spec === undefined || disconnected) return;

	let job: JobHandle | undefined;
	try {
		job = api.create();
		api.setKillOnClose(job);
		api.assignSelf(job);
	} catch (error) {
		await write({ type: "unavailable", reason: messageOf(error) }).catch(() => {});
		if (job !== undefined) api.close(job);
		return;
	}
	try {
		await write({ type: "ready" });
	} catch {
		try {
			api.terminate(job, 1);
		} finally {
			api.close(job);
		}
		return;
	}
	if (disconnected) {
		try {
			api.terminate(job, 1);
		} finally {
			api.close(job);
		}
		return;
	}

	await new Promise<void>((resolve) => {
		let finished = false;
		let spawned = false;
		let child: JobChild;
		const finish = async (exit?: { code: number | null; signal: string | null }) => {
			if (finished) return;
			finished = true;
			if (exit !== undefined) await write({ type: "exit", ...exit }).catch(() => {});
			try {
				api.terminate(job!, exit?.code ?? 1);
			} finally {
				api.close(job!);
				resolve();
			}
		};
		control.onClose(() => finish());
		try {
			child = start(spec);
		} catch (error) {
			void write({ type: "failed", message: messageOf(error) })
				.catch(() => {})
				.then(() => finish());
			return;
		}
		child.once("spawn", () => {
			spawned = true;
			void write({ type: "started" }).catch(() => finish());
		});
		child.once("error", (error) => {
			if (spawned) {
				void finish({ code: 1, signal: null });
				return;
			}
			void write({ type: "failed", message: messageOf(error) })
				.catch(() => {})
				.then(() => finish());
		});
		child.once("exit", (code, signal) => {
			void finish({ code, signal });
		});
	});
}

/** Control arrives on fd 3 and status leaves on fd 4; a write to the pipe being read ends that read on Windows. */
function fdControl(): JobControl {
	const input = createReadStream("", { fd: 3, autoClose: false }) as ReadStream;
	const output = createWriteStream("", { fd: 4, autoClose: false }) as WriteStream;
	let resolveReceive: (spec: ContainedLaunch | undefined) => void = () => {};
	let received = false;
	let closeListener: (() => void) | undefined;
	const receivedSpec = new Promise<ContainedLaunch | undefined>((resolve) => {
		resolveReceive = resolve;
	});
	let held: Buffer[] = [];
	let size = 0;
	const deliver = (spec: ContainedLaunch | undefined): void => {
		if (received) return;
		received = true;
		held = [];
		size = 0;
		resolveReceive(spec);
	};
	const take = (bytes: Buffer): void => {
		const value = parseJson(bytes.toString("utf8"));
		deliver(validLaunch(value) ? value : undefined);
	};
	const push = (chunk: Buffer): void => {
		if (received) return;
		const at = chunk.indexOf(0x0a);
		if (at === -1) {
			size += chunk.length;
			if (size > MAX_LAUNCH_BYTES) {
				deliver(undefined);
				return;
			}
			held.push(chunk);
			return;
		}
		take(held.length === 0 ? chunk.subarray(0, at) : Buffer.concat([...held, chunk.subarray(0, at)]));
	};
	input.on("data", push);
	input.on("end", () => {
		deliver(undefined);
		closeListener?.();
	});
	input.on("error", () => {
		deliver(undefined);
		closeListener?.();
	});
	return {
		receive: () => receivedSpec,
		onClose(listener) {
			const previous = closeListener;
			closeListener = () => {
				previous?.();
				listener();
			};
		},
		write(status) {
			return new Promise<void>((resolve, reject) => {
				try {
					output.write(`${stringifyJson(status)}\n`, (error) => (error ? reject(error) : resolve()));
				} catch (error) {
					reject(error);
				}
			});
		},
	};
}

function spawnCli(spec: ContainedLaunch): JobChild {
	return spawn(spec.program, spec.args, {
		cwd: spec.cwd,
		env: { ...spec.env },
		stdio: "inherit",
		windowsHide: true,
		windowsVerbatimArguments: spec.verbatim,
	});
}

if (import.meta.main) {
	runJobLauncher(fdControl(), nativeJobApi(), spawnCli).catch((error: unknown) => {
		console.error(messageOf(error));
		process.exitCode = 1;
	});
}
