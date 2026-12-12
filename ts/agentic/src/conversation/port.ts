// What a run works through, and how it waits for a request or a stop.

import type { Ids } from "@nyaaai/contract/id";
import type { AnswerSpec, ConversationOptions, LiveFrame } from "@nyaaai/contract/shapes/conversation";
import type { Notice } from "@nyaaai/contract/shapes/health";
import type { Unresolved } from "@nyaaai/contract/shapes/model";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type { Thread, TurnEndEntry, TurnOutcome } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import type { Scheduler } from "@nyaaai/contract/time";
import type { Ended } from "../lifecycle/lifecycle";
import type { RequestSizer } from "./budget";
import type { ConversationEngine, ConversationHost } from "./conversation";
import type { Front } from "./front";
import type { Next } from "./inbox";

////////////////////////////////
//  Interfaces & Types

/** Front held between cold points. */
export interface Fronts {
	/** Undefined until a cold point. */
	held(): Front | undefined;
	/** From current conversation options. */
	live(): Front;
	/** Takes reloads through `seen`. */
	hold(front: Front, seen: number | undefined): void;
	/** Newest pending reload. */
	reloading(): number | undefined;
	/** The next request takes the live front. */
	reload(): void;
	/** The loaded skills among the current options' pinned items the mode does not keep, oldest first. */
	skills(): readonly PinnedItem[];
	/** Takes those skills' items out of the current options. */
	drop(skills: readonly string[]): void;
}

/** What a run reads and does through its conversation. */
export interface RunPort {
	engine: ConversationEngine;
	host: ConversationHost;
	options: ConversationOptions;
	fronts: Fronts;
	ids: Ids;
	/** Stamps events. */
	scheduler: Scheduler;
	/** Judges every request's fit. Learns from the steps so far. */
	sizer: RequestSizer;
	runId: string;
	/** Aborted at a stop or the run's deadline. */
	signal: AbortSignal;
	ended(): "deadline" | "caller" | undefined;
	/** The working copy. */
	thread(): Thread;
	/** Queued once nothing else is, after what the run made before it. Resolves once the host stored the event. */
	land(event: ThreadEvent): Promise<void>;
	/** As `land`, for a frame; resolves once shown. */
	tell(frame: LiveFrame): Promise<void>;
	/** Acts at the moment nothing waits to be stored or shown. Every read of the record and every request goes through it. */
	quiet<T>(act: () => T): Promise<Awaited<T>>;
	/** Decides the cap, the take and the close at once. */
	next(more: boolean, atCap: boolean): Next;
	/** Records the taken messages after that step. */
	takeAll(messages: readonly string[], after: string): Promise<void>;
	/** What the final answer must hold. */
	answer: AnswerSpec | undefined;
	/** Adds an engine's message the step after that one sees. */
	correct(text: string, after: string): Promise<void>;
	/** The step cap ended the run. */
	capped(): void;
	/** The run takes no more messages. */
	seal(): void;
}

/** A request's end: undefined when the stop came first. */
type Outcome<T> = { value: T } | { error: unknown } | undefined;

export interface RunEnded {
	outcome: TurnOutcome;
	/** The last step's finish. */
	finish?: string;
	/** What the turn's end holds beside its outcome. */
	held?: Pick<TurnEndEntry, "answer" | "question" | "issues" | "last">;
}

////////////////////////////////
//  Constants

export const STOPPED: RunEnded = { outcome: "stopped" };

export const FAILED: RunEnded = { outcome: "failed" };

////////////////////////////////
//  Functions & Helpers

export function refused(routes: Unresolved): Notice {
	return { kind: routes.refusal, ...(routes.entry === undefined ? {} : { entry: routes.entry }) };
}

/** How a request ended: its answer, its failure, or undefined when the stop came first. Never rejects. */
export function ended<T>(signal: AbortSignal, request: () => Promise<T>): Promise<Outcome<T>> {
	if (signal.aborted) return Promise.resolve(undefined);
	return new Promise<Outcome<T>>((resolve) => {
		const stop = () => resolve(undefined);
		signal.addEventListener("abort", stop, { once: true });
		const settle = (outcome: Outcome<T>) => {
			signal.removeEventListener("abort", stop);
			resolve(outcome);
		};
		let answer: Promise<T>;
		try {
			answer = request();
		} catch (error) {
			answer = Promise.reject(error);
		}
		answer.then(
			(value) => settle({ value }),
			(error) => settle({ error }),
		);
	});
}

/** Asks at rest and takes the answer at rest. Undefined once stopped: whatever came is dropped. */
export async function asked<T>(p: RunPort, request: () => Promise<T>): Promise<{ value: T } | undefined> {
	const outcome = await p.quiet(() => ended(p.signal, request));
	return p.quiet(() => {
		if (p.signal.aborted || outcome === undefined) return undefined;
		if ("error" in outcome) throw outcome.error;
		return outcome;
	});
}

export async function endedAs(p: RunPort, ended: Ended): Promise<RunEnded> {
	if (ended.kind === "stopped") return STOPPED;
	const stopped = await p.quiet(() => {
		if (p.signal.aborted) return true;
		// Sealed before the notice lands.
		p.seal();
		return false;
	});
	if (stopped) return STOPPED;
	await p.land({ kind: "notice", id: p.ids.newId(), runId: p.runId, at: p.scheduler.nowMs(), notice: ended.notice });
	return FAILED;
}
