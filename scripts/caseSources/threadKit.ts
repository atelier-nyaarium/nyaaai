// Builders for conversation record cases.

import type { Coverage, StepPart, StoredCall, Thread } from "@nyaaai/contract/shapes/thread";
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

/** A damaged step, a damaged usage row and a row of an unknown kind. */
export const DAMAGED_STEP: Thread = {
	version: 1,
	id: "t1",
	title: "",
	createdAt: 0,
	lastActivity: 0,
	runs: [{ id: "r1", startedAt: 1, settledAt: 3, end: "done" }],
	entries: [
		{ kind: "message", id: "m1", at: 1, runId: "r1", text: "m1", startsRun: true },
		{ kind: "damaged", value: { kind: "step", id: "s1", at: 2, runId: "r1", parts: "oops" } },
		{ kind: "damaged", value: { kind: "usage", id: "u1", at: 2, tokens: 3 } },
		{ kind: "voiceNote", id: "v1", clip: "a.ogg" },
	],
};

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

export const summary = (id: string, runId: string, at: number, rest: object = {}): ThreadEvent => ({
	kind: "summary",
	id,
	runId,
	at,
	text: id,
	covers: NO_COVER,
	restored: [],
	retired: [],
	...rest,
});

export const read = (id: string) => ({
	id,
	callId: `c-${id}`,
	tool: "read",
	arguments: "{}",
	text: id,
	isError: false,
});

/** Whole runs, each voiding the coverage when rewound. */
export const runs = (...ids: string[]): Coverage => ({ ...NO_COVER, runs: ids, affectedRuns: ids });

export const rewind = (id: string, at: number, entry: string, ...ids: string[]): ThreadEvent => ({
	kind: "rewind",
	id,
	at,
	entry,
	runs: ids,
});

/** A compact cut when it has a summary. */
export const cut = (id: string, at: number, through: string, summary?: string): EventOf<"cut"> => ({
	kind: "cut",
	id,
	at,
	mode: summary === undefined ? "clear" : "compact",
	through,
	...(summary === undefined ? {} : { summary: { text: summary } }),
});
