// What a tool host is given: tools, mounts, and its consumer's ports.

import type { Json } from "@nyaaai/contract/schemaExport";
import type { ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { CallEffect, Slots } from "@nyaaai/contract/shapes/thread";
import type { ToolDescriptor, ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";

////////////////////////////////
//  Interfaces & Types

/** What a handler is given beside its input. */
export interface Invocation<C> {
	/** Names the call to its caller. */
	id: string;
	/** Ends at a cancel. */
	signal: AbortSignal;
	context: C;
	/** Characters the answer may fill. */
	room?: number;
	/** A read run again after a compaction. */
	restores: boolean;
}

/** A handler's answer: a value, or a failure it expected. A throw is a crash. */
export type Ran =
	| { ok: true; value: Json; effect?: CallEffect; note?: string; slots?: Slots }
	| { ok: false; error: ToolFailure; effect?: CallEffect; slots?: Slots };

/** A check the schema subset cannot hold. */
export interface Rule {
	/** Fixed; the model reads it. */
	message: string;
	holds(input: Json): boolean;
}

/** `source` comes from the mount. */
export type Declared = Omit<ToolDescriptor, "source">;

export interface Tool<C> {
	descriptor: Declared;
	rules?: readonly Rule[];
	run(input: Json, call: Invocation<C>): Promise<Ran>;
}

export interface Mount<C> {
	source: string;
	tools?: readonly Tool<C>[];
	/** Listings the engine answers itself. */
	answered?: readonly ToolListing[];
	/** Refuses a tool that may write. */
	readOnly?: true;
}

export type MountCode =
	| "duplicate"
	| "badName"
	| "badInputSchema"
	| "badOutputSchema"
	| "notReadOnly"
	/** `restores` or `pinned` on a tool that may write. */
	| "restoresWrite"
	/** A handler on a tool the engine answers. */
	| "engineAnswers"
	/** No handler, and no trait the engine answers. */
	| "noHandler"
	/** More than one trait the engine answers. */
	| "manyTraits";

export interface MountProblem {
	tool: string;
	code: MountCode;
	/** Of a schema. */
	issues?: string[];
}

export type Mounted = { ok: true; unmount(): void } | { ok: false; problems: MountProblem[] };

/** A call as a door hands it over. `K` is the door's own name for who calls. */
export interface Envelope<K> {
	caller: K;
	/** Names the call to its caller. */
	id: string;
	tool: string;
	/** Parsed JSON. */
	input: unknown;
	restores?: true;
	room?: number;
	/** Fingerprint of the tool as the caller was shown it; one that differs is refused. */
	expects?: string;
}

export interface Bound<C> {
	context: C;
	/** Ends when the caller's work does; joined with the door's. */
	signal?: AbortSignal;
	/** Runs once, when the call settled. */
	release?(): void;
}

export type Resolved<C> = { ok: true; bound: Bound<C> } | { ok: false; error: ToolFailure };

export interface Admission<K, C> {
	envelope: Envelope<K>;
	descriptor: ToolDescriptor;
	context: C;
}

export interface Admitted<K, C> extends Admission<K, C> {
	/** Checked. */
	input: Json;
	signal: AbortSignal;
}

/** Runs the handler; each absent argument is the admitted call's. A rewritten input is checked again. */
export type Next<C> = (input?: Json, context?: C) => Promise<ToolOutcome>;

/** A call that ended; what it never reached is absent. */
export interface Settled<K, C> {
	envelope: Envelope<K>;
	descriptor?: ToolDescriptor;
	context?: C;
}

/** The consumer's part in every call. A throw from one answers `hostFailed`. */
export interface HostPorts<K, C> {
	/** Who calls, and with what. */
	resolve(envelope: Envelope<K>): Promise<Resolved<C>>;
	/** Before any input is read. */
	admit?(call: Admission<K, C>): Promise<ToolFailure | undefined>;
	/** May refuse, rewrite the input, call `next` any number of times, and change the outcome. */
	around?(call: Admitted<K, C>, next: Next<C>): Promise<ToolOutcome>;
	/** Sees every outcome, last. */
	settled?(call: Settled<K, C>, outcome: ToolOutcome): Promise<ToolOutcome>;
}

export interface HostOptions<K, C> extends HostPorts<K, C> {
	/** UTF-8 bytes of one call's strings and keys. */
	maxInputBytes?: number;
	/** Told after the mounts changed. */
	onChange?(): void;
}
