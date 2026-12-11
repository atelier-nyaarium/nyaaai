// Requests and notices as JSON lines over a child's pipes.

import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { systemScheduler } from "@nyaaai/contract/time";
import { type LaunchSpec, launch } from "@nyaaai/process/spawn";
import type { Sink, Stream } from "@nyaaai/process/spool";
import { rowOf } from "./handoffReader";

////////////////////////////////
//  Interfaces & Types

/** What one line of a peer means. */
export type RpcLine =
	| { kind: "answer"; id: number; result: unknown }
	| { kind: "refused"; id: number; message: string; code?: number }
	| { kind: "notice"; method: string; params: unknown }
	/** The peer asks; `id` goes back as it came. */
	| { kind: "request"; id: string | number; method: string; params: unknown }
	| { kind: "other" };

export type RpcFailureKind = "refused" | "timeout" | "closed";

export interface RpcPeer {
	/** Rejects with an `RpcFailure`. */
	call(method: string, params: unknown, timeoutMs?: number): Promise<unknown>;
	notify(method: string, params: unknown): void;
	/** The oldest notice of that method not yet taken. Rejects with an `RpcFailure`. */
	notice(method: string, timeoutMs?: number): Promise<unknown>;
	/** Ends the child and its group. */
	close(): Promise<void>;
}

interface Waiter {
	resolve(value: unknown): void;
	reject(error: RpcFailure): void;
}

////////////////////////////////
//  Constants

export const RPC_TIMEOUT_MS = 60_000;

/** The code of a method the host does not serve. */
const METHOD_NOT_FOUND = -32601;

const UNSERVED = "The host serves no requests.";

////////////////////////////////
//  Classes

export class RpcFailure extends Error {
	constructor(
		readonly kind: RpcFailureKind,
		message: string,
		readonly code?: number,
	) {
		super(message);
		this.name = "RpcFailure";
	}
}

////////////////////////////////
//  Functions & Helpers

const line = (message: object): string => `${stringifyJson({ jsonrpc: "2.0", ...message })}\n`;

export const rpcRequest = (id: number, method: string, params: unknown): string => line({ id, method, params });

export const rpcNotice = (method: string, params: unknown): string => line({ method, params });

/** The answer to a request of the peer's. */
export const rpcRefusal = (id: string | number): string =>
	line({ id, error: { code: METHOD_NOT_FOUND, message: UNSERVED } });

/** Whole lines of what came so far, and the rest. */
export function rpcLines(held: string, chunk: string): { lines: string[]; rest: string } {
	const lines = `${held}${chunk}`.split("\n");
	const rest = lines.pop() ?? "";
	return { lines, rest };
}

/** An answer's id is a whole number, never text read as one. */
export function rpcLine(text: string): RpcLine {
	const row = rowOf(parseJson(text));
	if (row === undefined) return { kind: "other" };
	const { id, method } = row;
	if (typeof method === "string") {
		const params = row["params"] ?? null;
		return typeof id === "string" || typeof id === "number"
			? { kind: "request", id, method, params }
			: { kind: "notice", method, params };
	}
	if (typeof id !== "number" || !Number.isSafeInteger(id)) return { kind: "other" };
	const error = rowOf(row["error"]);
	if (error === undefined) return { kind: "answer", id, result: row["result"] ?? null };
	const { code, message } = error;
	return {
		kind: "refused",
		id,
		message: typeof message === "string" ? message : "",
		...(typeof code === "number" ? { code } : {}),
	};
}

////////////////////////////////
//  Functions

/** Launches the peer. Its error output is discarded. A request of its own is refused. */
export function rpcPeer(spec: Omit<LaunchSpec, "stdin" | "sink">): RpcPeer {
	const decoder = new TextDecoder();
	const pending = new Map<number, Waiter>();
	const notices: { method: string; params: unknown }[] = [];
	const awaited = new Map<string, Waiter[]>();
	let rest = "";
	let nextId = 1;
	let closed = false;

	const took = (read: RpcLine): void => {
		if (read.kind === "request") child.write(rpcRefusal(read.id));
		if (read.kind === "notice") {
			const waiter = awaited.get(read.method)?.shift();
			if (waiter === undefined) notices.push(read);
			else waiter.resolve(read.params);
		}
		if (read.kind !== "answer" && read.kind !== "refused") return;
		const waiter = pending.get(read.id);
		pending.delete(read.id);
		if (read.kind === "answer") waiter?.resolve(read.result);
		else waiter?.reject(new RpcFailure("refused", read.message, read.code));
	};
	const sink: Sink = {
		push(stream: Stream, bytes: Uint8Array) {
			if (stream !== "out") return;
			const split = rpcLines(rest, decoder.decode(bytes, { stream: true }));
			rest = split.rest;
			for (const text of split.lines) took(rpcLine(text));
		},
		finish() {},
	};
	const child = launch({ ...spec, stdin: "pipe", sink });
	void child.exited.then(() => {
		closed = true;
		const gone = new RpcFailure("closed", "The peer exited.");
		for (const waiter of [...pending.values(), ...[...awaited.values()].flat()]) waiter.reject(gone);
		pending.clear();
		awaited.clear();
	});

	/** Settles once, by the answer or the deadline. */
	const waited = (timeoutMs: number, what: string, hold: (waiter: Waiter) => () => void): Promise<unknown> =>
		new Promise((resolve, reject) => {
			if (closed) return reject(new RpcFailure("closed", "The peer exited."));
			let drop = (): void => {};
			const cancel = systemScheduler.schedule(timeoutMs, () => {
				drop();
				reject(new RpcFailure("timeout", `Timed out: ${what}`));
			});
			drop = hold({
				resolve(value) {
					cancel();
					resolve(value);
				},
				reject(error) {
					cancel();
					reject(error);
				},
			});
		});

	return {
		call: (method, params, timeoutMs = RPC_TIMEOUT_MS) =>
			waited(timeoutMs, method, (waiter) => {
				const id = nextId++;
				pending.set(id, waiter);
				if (!child.write(rpcRequest(id, method, params))) {
					pending.delete(id);
					waiter.reject(new RpcFailure("closed", "The peer exited."));
				}
				return () => pending.delete(id);
			}),
		notify: (method, params) => {
			child.write(rpcNotice(method, params));
		},
		notice: (method, timeoutMs = RPC_TIMEOUT_MS) => {
			const at = notices.findIndex((held) => held.method === method);
			if (at >= 0) return Promise.resolve(notices.splice(at, 1)[0]?.params);
			return waited(timeoutMs, method, (waiter) => {
				const waiting = awaited.get(method) ?? [];
				awaited.set(method, [...waiting, waiter]);
				return () => {
					awaited.set(
						method,
						(awaited.get(method) ?? []).filter((held) => held !== waiter),
					);
				};
			});
		},
		async close() {
			child.closeInput();
			child.signal("kill");
			await child.exited;
		},
	};
}
