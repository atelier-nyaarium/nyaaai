// One headless conversation: a record, the runs a host starts on it, and what each run asks its host.

import type { Ids } from "@nyaaai/contract/id";
import type {
	AnswerSpec,
	CompactionModel,
	ConversationOptions,
	ConversationRefusal,
	LiveFrame,
	MessageInput,
	StopReason,
	ToolAnswer,
	ToolCall,
	TurnResult,
} from "@nyaaai/contract/shapes/conversation";
import type { Notice } from "@nyaaai/contract/shapes/health";
import type { VisibleFile } from "@nyaaai/contract/shapes/history";
import type { Thread, TurnOutcome } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import { deadline, type Scheduler } from "@nyaaai/contract/time";
import type { RequestLifecycle } from "../lifecycle/lifecycle";
import type { Plan } from "../provider/resolver";
import { applyEvent } from "../thread/apply";
import { branchOf } from "../thread/branch";
import { knownEntries, planCut, redoable, rewindable, workingRun } from "../thread/entries";
import { answerProblems } from "./answer";
import { TokenEstimator } from "./budget";
import { summaryThrough } from "./compaction";
import type { RunEnded, RunPort } from "./port";
import { workRun } from "./run";

////////////////////////////////
//  Interfaces & Types

/** What a conversation asks of its host. Each call waits for its answer. */
export interface ConversationHost {
	/** Resolves once the event is stored. */
	store(event: ThreadEvent): Promise<void>;
	/** The state note for the next step, or null. */
	state(runId: string): Promise<string | null>;
	/** Runs one call. The signal ends at a stop. */
	call(call: ToolCall, signal: AbortSignal): Promise<ToolAnswer>;
	/** The files the next request has in view. */
	seen(runId: string, files: readonly VisibleFile[]): Promise<void>;
	/** The compaction model set now, or null. Without it, history that does not fit is dropped. */
	compactor?(): Promise<CompactionModel | null>;
	/** Shown while a run works; never stored. */
	live?(frame: LiveFrame): void;
}

/** The parts of a composed engine a run uses; a tester gives its own. */
export interface ConversationEngine {
	resolver: { routes: Plan };
	lifecycle: Pick<RequestLifecycle, "begin">;
}

export interface ConversationDeps {
	engine: ConversationEngine;
	host: ConversationHost;
	/** Stamps each event and times a run's deadline. */
	scheduler: Scheduler;
	/** Names messages, runs, notices and turn ends. */
	ids: Ids;
	thread: Thread;
	options: ConversationOptions;
	/** Resolves when whoever asks this conversation is at rest. Its run waits for that too. */
	ready?: () => Promise<void>;
}

export interface SendOptions {
	/** The run stops after this long. */
	deadlineMs?: number;
	/** The final answer holds this, or the run ends `schemaFailed`. */
	answer?: AnswerSpec;
}

/** `notice` says why one failed. */
export type Refused = { ok: false; refusal: ConversationRefusal; notice?: Notice };

export type Sent = { ok: true; result: TurnResult } | Refused;

export type Steered = { ok: true; message: string } | Refused;

interface Working {
	id: string;
	stop: AbortController;
	/** Ends at a stop or the deadline. */
	signal: AbortSignal;
	stopped?: StopReason;
	/** Joined messages no step has taken, oldest first. */
	waiting: string[];
	/** False once the run takes no more messages. */
	taking: boolean;
	/** The run's end is decided; a stop changes nothing. */
	closed: boolean;
}

////////////////////////////////
//  Classes

export class Conversation {
	private thread: Thread;
	private readonly estimator = new TokenEstimator();
	private working: Working | undefined;
	/** Stops the compaction made between runs. */
	private compacting: AbortController | undefined;
	/** What the host is sent with no answer owed, events and frames, one at a time in the order queued. */
	private outbox: Promise<void> = Promise.resolve();
	/** What a run makes, in the order made; each joins the outbox once it is empty. */
	private runSide: Promise<void> = Promise.resolve();
	/** A store failed: the working copy is ahead of the host's record. */
	private broken: { error: unknown } | undefined;

	constructor(private readonly d: ConversationDeps) {
		this.thread = d.thread;
	}

	/** The record as the events so far leave it. */
	current(): Thread {
		return this.thread;
	}

	/** Starts a run on a new message and answers how it ended. Throws what a host request threw, the run ended failed. */
	async send(input: MessageInput, options: SendOptions = {}): Promise<Sent> {
		if (this.broken !== undefined) throw this.broken.error;
		if (this.busy()) return { ok: false, refusal: "busy" };
		const problems = options.answer === undefined ? [] : answerProblems(options.answer);
		if (problems.length > 0) throw new Error(`The answer schema cannot be checked. ${problems.join(" ")}`);
		const { ids, scheduler } = this.d;
		const { model, effort } = this.thread;
		const runId = ids.newId();
		const message = ids.newId();
		const at = scheduler.nowMs();
		const stop = new AbortController();
		const limit =
			options.deadlineMs === undefined ? undefined : deadline(scheduler, options.deadlineMs, stop.signal);
		const signal = limit?.signal ?? stop.signal;
		const run: Working = { id: runId, stop, signal, waiting: [], taking: true, closed: false };
		this.working = run;
		const closed = (outcome: TurnOutcome, held: RunEnded["held"] = {}) => {
			run.taking = false;
			run.closed = true;
			const now = scheduler.nowMs();
			return this.fromRun(() =>
				this.land(
					{ kind: "turnEnd", id: ids.newId(), runId: run.id, at: now, outcome, ...held },
					{ kind: "runSettled", runId: run.id, at: now, end: outcome },
				),
			);
		};
		try {
			// One item: a command made while it lands finds the run.
			await this.land(
				{ kind: "message", id: message, at, ...input },
				{
					kind: "runStarted",
					id: run.id,
					at,
					...(model === undefined ? {} : { model }),
					...(effort === undefined ? {} : { effort }),
				},
				{ kind: "messageBound", message, runId: run.id, startsRun: true },
				{ kind: "runLive", runId: run.id, at },
			);

			let ended: RunEnded;
			try {
				ended = await workRun(this.port(run, signal, () => limit?.ended(), options.answer));
			} catch (error) {
				if (this.broken === undefined) await closed("failed");
				throw error;
			}
			if (signal.aborted) run.stopped ??= limit?.ended() === "deadline" ? "deadline" : "person";
			const { stopped } = run;
			const outcome = stopped === undefined ? ended.outcome : "stopped";
			const held = stopped === undefined ? ended.held : undefined;
			await closed(outcome, held);
			return {
				ok: true,
				result: {
					runId: run.id,
					outcome,
					...(outcome === "done" && ended.finish !== undefined ? { finish: ended.finish } : {}),
					...(stopped === undefined ? {} : { stopped }),
					...held,
				},
			};
		} finally {
			limit?.clear();
			this.working = undefined;
		}
	}

	/** Adds a message to the working run; the step after the current one sees it. */
	async steer(input: MessageInput): Promise<Steered> {
		const run = this.working;
		if (run === undefined || !run.taking || run.signal.aborted) return { ok: false, refusal: "noRun" };
		const message = this.d.ids.newId();
		run.waiting.push(message);
		await this.land(
			{ kind: "message", id: message, at: this.d.scheduler.nowMs(), ...input },
			{ kind: "messageBound", message, runId: run.id, startsRun: false },
		);
		return { ok: true, message };
	}

	/** Takes back a steered message no step has taken. */
	async withdraw(message: string): Promise<{ ok: true } | Refused> {
		const run = this.working;
		const at = run?.waiting.indexOf(message) ?? -1;
		if (run === undefined || at < 0) return { ok: false, refusal: "taken" };
		run.waiting.splice(at, 1);
		await this.land({ kind: "messageWithdrawn", message });
		return { ok: true };
	}

	/** Stops the working run, or a compaction between runs. The call in flight is dropped. */
	interrupt(reason: "person" | "deadline" = "person"): void {
		const run = this.working;
		this.compacting?.abort();
		if (run === undefined || run.closed || run.signal.aborted) return;
		run.stopped = reason;
		run.taking = false;
		run.stop.abort();
		// The run's next landing reports a failed store.
		void this.land({ kind: "stopRequested", runId: run.id, at: this.d.scheduler.nowMs() }).catch(() => {});
	}

	/** Hides the runs from this message on. The next message deletes them. */
	async rewind(message: string): Promise<{ ok: true; rewind: string } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const runs = rewindable(this.thread, message);
		if (runs === null || runs.length === 0) return { ok: false, refusal: "nothing" };
		const rewind = this.d.ids.newId();
		await this.land({ kind: "rewind", id: rewind, at: this.d.scheduler.nowMs(), entry: message, runs });
		return { ok: true, rewind };
	}

	/** Undoes the latest rewind. */
	async redo(): Promise<{ ok: true } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const rewind = redoable(this.thread);
		if (rewind === null) return { ok: false, refusal: "nothing" };
		await this.land({ kind: "redo", rewind });
		return { ok: true };
	}

	/** Clears everything through this row out of what a model is sent. The next message deletes it. */
	async clearAbove(row: string): Promise<{ ok: true; cut: string } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const through = planCut(this.thread, row);
		if (through === null) return { ok: false, refusal: "nothing" };
		const cut = this.d.ids.newId();
		await this.land({ kind: "cut", id: cut, at: this.d.scheduler.nowMs(), mode: "clear", through });
		return { ok: true, cut };
	}

	/** As `clearAbove`, leaving a summary of it. The conversation is busy until then. */
	async compactAbove(row: string): Promise<{ ok: true; cut: string } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const { engine, host, ids, scheduler, options } = this.d;
		const { estimator } = this;
		const stop = new AbortController();
		const { signal } = stop;
		this.compacting = stop;
		try {
			const made = await this.atRest(() =>
				summaryThrough(
					{ engine, scheduler, ids, tag: options.tag, estimator, signal },
					{
						thread: this.thread,
						row,
						use: options.use,
						compactor: async () => (await host.compactor?.()) ?? null,
					},
				),
			);
			for (const paid of made.rows) await this.land(paid);
			if ("error" in made) throw made.error;
			if (!made.ok) {
				const { refusal, notice } = made;
				return { ok: false, refusal, ...(notice === undefined ? {} : { notice }) };
			}
			const cut = ids.newId();
			const { through, summary } = made;
			await this.land({ kind: "cut", id: cut, at: scheduler.nowMs(), mode: "compact", through, summary });
			return { ok: true, cut };
		} finally {
			this.compacting = undefined;
		}
	}

	/** Undoes a cut the next message has not made permanent. */
	async uncut(cut: string): Promise<{ ok: true } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const held = knownEntries(this.thread).some((entry) => entry.kind === "cut" && entry.id === cut);
		if (!held) return { ok: false, refusal: "nothing" };
		await this.land({ kind: "uncut", cut });
		return { ok: true };
	}

	/** The rows shown at or above this row as a record of their own; the host stores and opens it. */
	branch(through: string): { ok: true; thread: Thread } | Refused {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const { ids, scheduler } = this.d;
		const thread = branchOf(this.thread, through, { id: ids.newId(), now: scheduler.nowMs() });
		return thread === null ? { ok: false, refusal: "nothing" } : { ok: true, thread };
	}

	private busy(): boolean {
		return this.working !== undefined || this.compacting !== undefined || workingRun(this.thread) !== undefined;
	}

	private port(
		run: Working,
		signal: AbortSignal,
		ended: () => "deadline" | "caller" | undefined,
		answer: AnswerSpec | undefined,
	): RunPort {
		const { engine, host, scheduler, ids, options } = this.d;
		return {
			engine,
			host,
			options,
			ids,
			scheduler,
			estimator: this.estimator,
			runId: run.id,
			signal,
			ended: () => (run.stopped === "deadline" ? "deadline" : ended()),
			thread: () => this.thread,
			land: (event) => this.fromRun(() => this.land(event)),
			tell: (frame) => this.fromRun(() => this.tell(frame)),
			quiet: (act) => this.quiet(act),
			waiting: () => run.waiting.length,
			take: (after) => {
				const taken = run.waiting.splice(0);
				return { taken, land: () => this.takeAll(taken, after) };
			},
			answer,
			correct: (text, after) => {
				const message = ids.newId();
				return this.fromRun(() =>
					this.land(
						{ kind: "message", id: message, at: scheduler.nowMs(), engine: true, text },
						{ kind: "messageBound", message, runId: run.id, startsRun: false },
						{ kind: "messageTaken", message, after },
					),
				);
			},
			capped: () => {
				run.stopped ??= "stepCap";
				run.taking = false;
			},
			closing: () => {
				run.taking = false;
			},
		};
	}

	private takeAll(messages: readonly string[], after: string): Promise<void> {
		return this.fromRun(() =>
			this.land(...messages.map((message): ThreadEvent => ({ kind: "messageTaken", message, after }))),
		);
	}

	/** Changes the working copy, then waits for the host to store it. Several land back to back. */
	private land(...events: ThreadEvent[]): Promise<void> {
		return this.queued(async () => {
			if (this.broken !== undefined) throw this.broken.error;
			for (const event of events) {
				const next = applyEvent(this.thread, event);
				if (typeof next === "string") throw new Error(`The record refused ${event.kind}: ${next}.`);
				this.thread = next;
				try {
					await this.d.host.store(event);
				} catch (error) {
					this.broken = { error };
					// The run can record nothing more.
					this.working?.stop.abort();
					throw error;
				}
			}
		});
	}

	/** Shows the host a frame, after everything made before it. What the host does with it never fails a run. */
	private tell(frame: LiveFrame): Promise<void> {
		return this.queued(async () => {
			try {
				this.d.host.live?.(frame);
			} catch {
				// A host's display is its own.
			}
		});
	}

	/** Acts at the moment nothing is queued, what was queued meanwhile included. Throws a failed store's error. */
	private async atRest<T>(act: () => T): Promise<Awaited<T>> {
		for (;;) {
			const last = this.outbox;
			await last;
			if (last !== this.outbox) continue;
			if (this.broken !== undefined) throw this.broken.error;
			return await act();
		}
	}

	/** As `atRest`, once everything the run made has left the outbox too. */
	private async quiet<T>(act: () => T): Promise<Awaited<T>> {
		for (;;) {
			const side = this.runSide;
			await side;
			const last = this.outbox;
			await last;
			if (side !== this.runSide || last !== this.outbox) continue;
			if (this.d.ready !== undefined) {
				await this.d.ready();
				if (side !== this.runSide || last !== this.outbox) continue;
			}
			if (this.broken !== undefined) throw this.broken.error;
			return await act();
		}
	}

	/** Queues what a run made once the outbox is empty, after what the run made before it. */
	private fromRun(queue: () => Promise<void>): Promise<void> {
		const done = this.runSide.then(() => this.atRest(queue));
		this.runSide = done.catch(() => {});
		return done;
	}

	private queued(work: () => Promise<void>): Promise<void> {
		const done = this.outbox.then(work);
		this.outbox = done.catch(() => {});
		return done;
	}
}

////////////////////////////////
//  Functions & Helpers

/** A conversation over a record a host stores. */
export function open(deps: ConversationDeps): Conversation {
	return new Conversation(deps);
}
