// Builders for conversation record cases.

import type { StepPart, StoredCall, Thread } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";

////////////////////////////////
//  Interfaces & Types

type EventOf<K extends ThreadEvent["kind"]> = Extract<ThreadEvent, { kind: K }>;

////////////////////////////////
//  Constants

export const EMPTY: Thread = {
	version: 1,
	id: "t1",
	title: "",
	createdAt: 0,
	lastActivity: 0,
	runs: [],
	entries: [],
};

export const PRODUCER = { entry: "main", label: "Main", kind: "openrouter", model: "m/one" } as const;

export const NO_COVER = { runs: [], steps: [], messages: [], affectedRuns: [], elided: [] };

////////////////////////////////
//  Functions & Helpers

export const said = (id: string, at: number, text = id): ThreadEvent => ({ kind: "message", id, at, text });

export const bound = (message: string, runId: string, startsRun = true): ThreadEvent => ({
	kind: "messageBound",
	message,
	runId,
	startsRun,
});

export const started = (id: string, at: number): ThreadEvent => ({ kind: "runStarted", id, at });

export const settled = (runId: string, at: number, end: EventOf<"runSettled">["end"] = "done"): ThreadEvent => ({
	kind: "runSettled",
	runId,
	at,
	end,
});

/** Run `r<n>` opened by message `m<n>`. */
export const opened = (n: number, at: number): ThreadEvent[] => [
	started(`r${n}`, at),
	said(`m${n}`, at),
	bound(`m${n}`, `r${n}`),
];

/** A message joining a run in flight. */
export const joined = (id: string, runId: string, at: number): ThreadEvent[] => [said(id, at), bound(id, runId, false)];

export const text = (value: string): StepPart => ({ kind: "text", text: value });

export const call = (index: number, tool = "read"): StoredCall => ({ kind: "call", index, tool, arguments: "{}" });

export const step = (runId: string, id: string, at: number, parts: StepPart[] = [text(id)]): EventOf<"stepEnded"> => ({
	kind: "stepEnded",
	id,
	runId,
	at,
	producer: PRODUCER,
	parts,
});

export const result = (
	runId: string,
	stepId: string,
	index: number,
	rest: Partial<EventOf<"toolResult">> = {},
): ThreadEvent => ({
	kind: "toolResult",
	runId,
	stepId,
	index,
	status: "ok",
	result: { text: `${stepId}/${index}`, isError: false },
	...rest,
});

/** A whole run: opened, one step, settled. */
export const ran = (n: number, at: number): ThreadEvent[] => [
	...opened(n, at),
	step(`r${n}`, `s${n}`, at + 1),
	settled(`r${n}`, at + 2),
];
