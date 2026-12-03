// A settings page's client and its host's router, over one port.

import { CONTRACT_VERSION, compatibleVersions, decode, type z } from "@nyaaai/contract/shape";
import {
	type FailureCode,
	HostMessage,
	PageMessage,
	type RefusalCode,
	type SettingsSnapshot,
} from "@nyaaai/contract/shapes/settings";

////////////////////////////////
//  Interfaces & Types

/** One end of a page and its host. */
export interface Port {
	post(message: unknown): void;
	/** Answers its unsubscribe. */
	receive(listener: (message: unknown) => void): () => void;
}

export type PageRequest = Exclude<PageMessage, { type: "hello" | "cancel" }>;

export type RequestType = PageRequest["type"];

type ReadType = RequestType & HostMessage["type"];

type WithoutId<M> = M extends unknown ? Omit<M, "id"> : never;

/** A request before the client gives it an id. */
export type PageAsk = WithoutId<PageRequest>;

/** What a request is answered with; null: saved. */
export type Answer<T extends RequestType> = T extends ReadType
	? Omit<Extract<HostMessage, { type: T }>, "type" | "id">
	: null;

export type Outcome<T> =
	| { kind: "done"; value: T }
	| { kind: "refused"; code: RefusalCode }
	| { kind: "failed"; code: FailureCode | "superseded" | "incompatible" | "closed" };

export type PageState =
	/** No snapshot yet. */
	| { kind: "waiting" }
	| { kind: "ready"; snapshot: SettingsSnapshot }
	/** The host's version does not fit. */
	| { kind: "incompatible"; version: string };

/** A message of the host's own. */
export interface OwnMessage {
	/** Never a shared message's type. */
	type: string;
}

/** A refusal is its code. A throw is answered as `error`, or `cancelled` once the signal aborts. */
export type Handler<T extends RequestType> = (
	request: Extract<PageRequest, { type: T }>,
	signal: AbortSignal,
) => Promise<Answer<T> | RefusalCode> | Answer<T> | RefusalCode;

/** A request with no handler is answered `unsupported`. */
export type Handlers = { [T in RequestType]?: Handler<T> };

export interface RouterDeps {
	handlers: Handlers;
	/** A page opened or reloaded, and waits for a snapshot. */
	opened(): void;
	/** The page's version does not fit. */
	incompatible(version: string): void;
	/** What the page is not told. */
	failed(type: string, error: unknown): void;
	/** The page's messages of the host's own. */
	other?(message: unknown): void;
}

interface Pending {
	type: RequestType;
	settle(outcome: Outcome<unknown>): void;
}

interface Running {
	type: RequestType;
	abort: AbortController;
}

type Taken<M> = { kind: "shared"; message: M } | { kind: "malformed"; id?: string } | { kind: "own" };

////////////////////////////////
//  Constants

/** A newer one supersedes the older. */
const READS: ReadonlySet<RequestType> = new Set<ReadType>(["exportProviders", "browse", "detail", "usage"]);

const PAGE_TYPES = new Set<unknown>(PageMessage.options.map(({ shape }) => shape.type.value));

const HOST_TYPES = new Set<unknown>(HostMessage.options.map(({ shape }) => shape.type.value));

const HELLO = { type: "hello", version: CONTRACT_VERSION } as const;

////////////////////////////////
//  Functions & Helpers

function taken<S extends z.ZodType>(schema: S, types: ReadonlySet<unknown>, raw: unknown): Taken<z.output<S>> {
	const { type, id } = (typeof raw === "object" && raw !== null ? raw : {}) as { type?: unknown; id?: unknown };
	if (!types.has(type)) return { kind: "own" };
	const held = decode(schema, raw);
	if (held.ok) return { kind: "shared", message: held.value };
	return { kind: "malformed", ...(typeof id === "string" ? { id } : {}) };
}

////////////////////////////////
//  Classes

/** The page's end. */
export class PageClient {
	private shown: PageState = { kind: "waiting" };
	private compatible = false;
	private closed = false;
	private asked = 0;
	private readonly pending = new Map<string, Pending>();
	private readonly listeners = new Set<() => void>();
	private readonly off: () => void;

	constructor(
		private readonly port: Port,
		/** The host's own messages. */
		private readonly other: (message: unknown) => void = () => {},
	) {
		this.off = port.receive((raw) => this.take(raw));
		port.post(HELLO);
	}

	/** The same value until `subscribe` tells of a change. */
	readonly state = (): PageState => this.shown;

	readonly subscribe = (listener: () => void): (() => void) => {
		this.listeners.add(listener);
		return () => this.listeners.delete(listener);
	};

	send(message: OwnMessage): void {
		if (!this.closed && this.shown.kind !== "incompatible") this.port.post(message);
	}

	/** Never rejects. An abort asks the host to cancel; the answer says whether it did. */
	ask<A extends PageAsk>(ask: A, signal?: AbortSignal): Promise<Outcome<Answer<A["type"]>>> {
		return this.request(ask, signal) as Promise<Outcome<Answer<A["type"]>>>;
	}

	dispose(): void {
		this.closed = true;
		this.off();
		this.listeners.clear();
		this.endAll("closed");
	}

	private async request(ask: PageAsk, signal: AbortSignal | undefined): Promise<Outcome<unknown>> {
		if (this.closed) return { kind: "failed", code: "closed" };
		if (this.shown.kind === "incompatible") return { kind: "failed", code: "incompatible" };
		if (signal?.aborted) return { kind: "failed", code: "cancelled" };
		const id = `${++this.asked}`;
		const message = decode(PageMessage, { ...ask, id });
		if (!message.ok) return { kind: "failed", code: "malformed" };
		const { type } = ask;
		if (READS.has(type))
			for (const [older, held] of this.pending)
				if (held.type === type) this.settle(older, { kind: "failed", code: "superseded" });
		return new Promise((resolve) => {
			const cancel = () => this.port.post({ type: "cancel", id });
			signal?.addEventListener("abort", cancel);
			this.pending.set(id, {
				type,
				settle: (outcome) => {
					signal?.removeEventListener("abort", cancel);
					resolve(outcome);
				},
			});
			this.port.post(message.value);
		});
	}

	private take(raw: unknown): void {
		const held = taken(HostMessage, HOST_TYPES, raw);
		if (held.kind === "shared" && held.message.type === "hello") this.greeted(held.message.version);
		else if (!this.compatible) return;
		else if (held.kind === "own") this.other(raw);
		else if (held.kind === "malformed") {
			if (held.id !== undefined) this.settle(held.id, { kind: "failed", code: "malformed" });
		} else if (held.message.type === "snapshot") this.show({ kind: "ready", snapshot: held.message.snapshot });
		else if (held.message.type !== "hello") this.answered(held.message);
	}

	private greeted(version: string): void {
		this.compatible = compatibleVersions(version, CONTRACT_VERSION);
		if (this.compatible) {
			if (this.shown.kind === "incompatible") this.show({ kind: "waiting" });
			return;
		}
		this.show({ kind: "incompatible", version });
		this.endAll("incompatible");
	}

	private answered(message: Exclude<HostMessage, { type: "hello" | "snapshot" }>): void {
		const { type, id, ...value } = message;
		const asked = this.pending.get(id)?.type;
		if (message.type === "refused") this.settle(id, { kind: "refused", code: message.code });
		else if (message.type === "failed") this.settle(id, { kind: "failed", code: message.code });
		else if (asked !== undefined && type === (READS.has(asked) ? asked : "done"))
			this.settle(id, { kind: "done", value: type === "done" ? null : value });
		else this.settle(id, { kind: "failed", code: "malformed" });
	}

	/** Drops a late answer. */
	private settle(id: string, outcome: Outcome<unknown>): void {
		const held = this.pending.get(id);
		this.pending.delete(id);
		held?.settle(outcome);
	}

	private endAll(code: "incompatible" | "closed"): void {
		for (const id of [...this.pending.keys()]) this.settle(id, { kind: "failed", code });
	}

	private show(state: PageState): void {
		this.shown = state;
		for (const listener of [...this.listeners]) listener();
	}
}

/** The host's end. */
export class HostRouter {
	private compatible = false;
	private readonly running = new Map<string, Running>();
	private readonly off: () => void;

	constructor(
		private readonly port: Port,
		private readonly d: RouterDeps,
	) {
		this.off = port.receive((raw) => this.take(raw));
	}

	/** Dropped until a page is open. */
	show(snapshot: SettingsSnapshot): void {
		if (!this.compatible) return;
		const message = decode(HostMessage, { type: "snapshot", snapshot });
		if (message.ok) this.port.post(message.value);
		else this.d.failed("snapshot", new Error(`${message.path.join(".")}: ${message.message}`));
	}

	/** Dropped until a page is open. */
	send(message: OwnMessage): void {
		if (this.compatible) this.port.post(message);
	}

	/** Cancels what runs. */
	dispose(): void {
		this.off();
		this.reset();
	}

	private reset(): void {
		this.compatible = false;
		const held = [...this.running.values()];
		this.running.clear();
		for (const { abort } of held) abort.abort();
	}

	private take(raw: unknown): void {
		const held = taken(PageMessage, PAGE_TYPES, raw);
		if (held.kind === "shared" && held.message.type === "hello") this.greeted(held.message.version);
		else if (!this.compatible) return;
		else if (held.kind === "own") this.d.other?.(raw);
		else if (held.kind === "malformed") {
			if (held.id !== undefined) this.port.post({ type: "failed", id: held.id, code: "malformed" });
		} else if (held.message.type === "cancel") this.running.get(held.message.id)?.abort.abort();
		else if (held.message.type !== "hello") void this.run(held.message);
	}

	/** A new page's ids start over. */
	private greeted(version: string): void {
		this.reset();
		this.compatible = compatibleVersions(version, CONTRACT_VERSION);
		this.port.post(HELLO);
		if (this.compatible) this.d.opened();
		else this.d.incompatible(version);
	}

	private async run(request: PageRequest): Promise<void> {
		const { id, type } = request;
		const run: Running = { type, abort: new AbortController() };
		if (READS.has(type))
			for (const [older, held] of this.running)
				if (held.type === type) {
					this.running.delete(older);
					held.abort.abort();
				}
		this.running.set(id, run);
		const answer = await this.answer(request, run.abort.signal);
		if (this.running.get(id) !== run) return;
		this.running.delete(id);
		this.port.post(answer);
	}

	private async answer(request: PageRequest, signal: AbortSignal): Promise<HostMessage> {
		const { id, type } = request;
		const handler = this.d.handlers[type] as Handler<RequestType> | undefined;
		if (handler === undefined) return { type: "failed", id, code: "unsupported" };
		try {
			const answer = await handler(request, signal);
			if (typeof answer === "string") return { type: "refused", id, code: answer };
			const message = decode(HostMessage, answer === null ? { type: "done", id } : { ...answer, type, id });
			if (message.ok) return message.value;
			throw new Error(`${message.path.join(".")}: ${message.message}`);
		} catch (error) {
			if (signal.aborted) return { type: "failed", id, code: "cancelled" };
			this.d.failed(type, error);
			return { type: "failed", id, code: "error" };
		}
	}
}
