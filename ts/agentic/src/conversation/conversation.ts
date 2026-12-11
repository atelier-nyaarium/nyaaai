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
import type { Reminder } from "@nyaaai/contract/shapes/reminder";
import type { Slots, Thread, TurnOutcome } from "@nyaaai/contract/shapes/thread";
import type { ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { type Deadline, deadline, type Scheduler } from "@nyaaai/contract/time";
import type { RequestLifecycle } from "../lifecycle/lifecycle";
import type { Plan } from "../provider/resolver";
import { applyEvent, applyEvents } from "../thread/apply";
import { branchOf } from "../thread/branch";
import { clearable, knownEntries, NO_COVER, redoable, rewindable, uncompactable, workingRun } from "../thread/entries";
import { answerProblems } from "./answer";
import { RequestSizer } from "./budget";
import { summaryThrough } from "./compaction";
import { type Front, frontOf } from "./front";
import type { RunEnded, RunPort } from "./port";
import { lateCut } from "./results";
import { workRun } from "./run";

////////////////////////////////
//  Interfaces & Types

/** What a conversation asks of its host. Each call waits for its answer. */
export interface ConversationHost {
	/** Resolves once the event is stored. `thread` holds it already. */
	store(event: ThreadEvent, thread: Thread): Promise<void>;
	/** Floating reminders for the next step. */
	state(runId: string): Promise<readonly Reminder[]>;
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
	/** Sizes requests from here; learns into it. */
	sizer?: RequestSizer;
}

export interface SendOptions {
	/** The run stops after this long. */
	deadlineMs?: number;
	/** The final answer holds this, or the run ends `schemaFailed`. */
	answer?: AnswerSpec;
	/** Named by the host; made when absent. */
	runId?: string;
	/** The run's. */
	slots?: Slots;
}

/** `notice` says why one failed. */
export type Refused = { ok: false; refusal: ConversationRefusal; notice?: Notice };

export type Sent = { ok: true; result: TurnResult } | Refused;

export type Steered = { ok: true; message: string } | Refused;

/**
 * Where a said message went, once stored. `ended` is its run's end: it rejects with what a host request threw, and is
 * absent for a run this conversation is not working.
 */
export type Said =
	| { ok: true; delivery: "joined" | "started"; message: string; runId: string; ended: Promise<TurnResult> }
	| { ok: true; delivery: "already"; message: string; runId?: string; ended?: Promise<TurnResult> }
	| Refused;

export type HostApplied = { ok: true } | { ok: false; refusal: "busy" | ThreadRefusal };

interface Working {
	id: string;
	/** The message that starts it. */
	message: string;
	at: number;
	/** As they were when it was sent. */
	options: ConversationOptions;
	stop: AbortController;
	limit: Deadline | undefined;
	/** Ends at a stop or the deadline. */
	signal: AbortSignal;
	/** Set once it works. */
	ended?: Promise<TurnResult>;
	stopped?: StopReason;
	/** Joined messages no step has taken, oldest first. */
	waiting: string[];
	/** False once the run takes no more messages. */
	taking: boolean;
	/** The record holds it; false for good if its send was refused. */
	begun: boolean;
	/** The run's end is decided; a stop changes nothing. */
	closed: boolean;
}

////////////////////////////////
//  Constants

/** Change nothing a working run sends. */
const ASIDE: ReadonlySet<ThreadEvent["kind"]> = new Set(["usage", "titled", "configured", "custom", "slots"]);

////////////////////////////////
//  Classes

export class Conversation {
	private thread: Thread;
	private options: ConversationOptions;
	private readonly sizer: RequestSizer;
	/** Let go as the item that ends it begins, as `compacting` is: a host that sees the end can act on it. */
	private working: Working | undefined;
	/** The compaction made between runs; `begun` once its summary is asked for. */
	private compacting: { stop: AbortController; begun: boolean } | undefined;
	/** What the host is sent with no answer owed, events and frames, one at a time in the order queued. */
	private outbox: Promise<void> = Promise.resolve();
	/** What a run makes, in the order made; each joins the outbox once it is empty. */
	private runSide: Promise<void> = Promise.resolve();
	/** A store failed: the working copy is ahead of the host's record. */
	private broken: { error: unknown } | undefined;
	/** Frozen at the last cold point. */
	private front: Front | undefined;
	/** Of the options as they are; made once per change. */
	private live: Front | undefined;
	private reloads = 0;
	private reloadsTaken = 0;
	/** Calls that wait for the run or compaction to be let go. */
	private readonly resting: Array<() => void> = [];

	constructor(private readonly d: ConversationDeps) {
		this.thread = d.thread;
		this.options = d.options;
		this.sizer = d.sizer ?? new RequestSizer();
	}

	/** The record as the events so far leave it. */
	current(): Thread {
		return this.thread;
	}

	/** Rules, pinned items and tools wait for a cold point. */
	use(options: ConversationOptions): void {
		this.options = options;
		this.live = undefined;
	}

	/** Forces a new prefix on the next request. */
	reload(): void {
		this.reloads += 1;
	}

	/**
	 * Lands a host's own events, all or none. Between the engine's runs it takes whatever the record does, a run worked
	 * elsewhere included; during one, only what leaves the run alone.
	 */
	async apply(...events: ThreadEvent[]): Promise<HostApplied> {
		return this.queued(async () => {
			this.unbroken();
			const engaged = this.compacting?.begun === true || this.working?.begun === true;
			if (engaged && !events.every((event) => ASIDE.has(event.kind))) return { ok: false, refusal: "busy" };
			const refusal = this.refusalOf(events);
			if (refusal !== undefined) return { ok: false, refusal };
			// A result a host lands itself has no room; the ceiling holds it.
			await this.store(events.map((event) => (event.kind === "toolResult" ? lateCut(event) : event)));
			return { ok: true };
		});
	}

	/** Starts a run on a new message and answers how it ended. Throws what a host request threw, the run ended failed. */
	async send(input: MessageInput, options: SendOptions = {}): Promise<Sent> {
		this.unbroken();
		if (this.busy()) return { ok: false, refusal: "busy" };
		checkable(options.answer);
		const run = this.reserved(input, options);
		// One item: a command made while it lands finds the run.
		const begun = await this.queued(() => this.begun(run, input, options));
		if (typeof begun === "string") return { ok: false, refusal: begun };
		return { ok: true, result: await begun.ended };
	}

	/**
	 * Says one message: it joins the working run, or starts a run. One that is ending, or a compaction between runs, is
	 * waited out first. Answers once the message is stored.
	 */
	async say(input: MessageInput, options: SendOptions = {}): Promise<Said> {
		checkable(options.answer);
		for (;;) {
			const decided = await this.queued(() => this.placed(input, options));
			if (!("rest" in decided)) return decided;
			await decided.rest;
		}
	}

	/** One queue item: nothing lands between the look and the choice. */
	private async placed(input: MessageInput, options: SendOptions): Promise<Said | { rest: Promise<void> }> {
		this.unbroken();
		const run = this.working;
		const held = knownEntries(this.thread).find((entry) => entry.kind === "message" && entry.id === input.id);
		if (held?.kind === "message") {
			const mine = run !== undefined && run.id === held.runId;
			return {
				ok: true,
				delivery: "already",
				message: held.id,
				...(held.runId === undefined ? {} : { runId: held.runId }),
				...(mine && run.ended !== undefined ? { ended: run.ended } : {}),
			};
		}
		if (run?.ended !== undefined && run.taking && !run.signal.aborted) {
			const message = input.id ?? this.d.ids.newId();
			const at = this.d.scheduler.nowMs();
			await this.planned(
				() => [
					{ ...input, kind: "message", id: message, at },
					{ kind: "messageBound", message, runId: run.id, startsRun: false },
				],
				() => run.waiting.push(message),
			);
			return { ok: true, delivery: "joined", message, runId: run.id, ended: run.ended };
		}
		if (run !== undefined || this.compacting !== undefined) return { rest: this.rest() };
		if (workingRun(this.thread) !== undefined) return { ok: false, refusal: "busy" };
		const next = this.reserved(input, options);
		const begun = await this.begun(next, input, options);
		if (typeof begun === "string") return { ok: false, refusal: begun };
		return { ok: true, delivery: "started", message: next.message, runId: next.id, ended: begun.ended };
	}

	/** A run not yet in the record; the conversation is busy from here. */
	private reserved(input: MessageInput, options: SendOptions): Working {
		const { ids, scheduler } = this.d;
		const id = options.runId ?? ids.newId();
		const message = input.id ?? ids.newId();
		const at = scheduler.nowMs();
		const stop = new AbortController();
		const limit =
			options.deadlineMs === undefined ? undefined : deadline(scheduler, options.deadlineMs, stop.signal);
		const run: Working = {
			id,
			message,
			at,
			options: this.options,
			stop,
			limit,
			signal: limit?.signal ?? stop.signal,
			waiting: [],
			taking: true,
			begun: false,
			closed: false,
		};
		this.working = run;
		return run;
	}

	/** Lands a reserved run's start and sets it working, inside one queue item. Refused, the reservation is gone. */
	private async begun(
		run: Working,
		input: MessageInput,
		{ slots, answer }: SendOptions,
	): Promise<{ ended: Promise<TurnResult> } | ConversationRefusal> {
		const { id, message, at } = run;
		try {
			const refused = await this.planned(() => {
				if (workingRun(this.thread) !== undefined) return "busy";
				const { model, effort } = this.thread;
				return [
					{ ...input, kind: "message", id: message, at },
					{
						kind: "runStarted",
						id,
						at,
						...(model === undefined ? {} : { model }),
						...(effort === undefined ? {} : { effort }),
						...(slots === undefined ? {} : { slots }),
					},
					{ kind: "messageBound", message, runId: id, startsRun: true },
					{ kind: "runLive", runId: id, at },
				];
			});
			if (refused !== undefined) return refused;
			run.begun = true;
			// Held in an object: an async return would wait for the run.
			return { ended: this.worked(run, answer) };
		} finally {
			if (!run.begun) {
				run.limit?.clear();
				this.rested(run);
			}
		}
	}

	/** Works a begun run to its end. Rejects with what a host request threw, the run ended failed. */
	private worked(run: Working, answer: AnswerSpec | undefined): Promise<TurnResult> {
		const { ids, scheduler } = this.d;
		const { signal, limit } = run;
		const closed = (outcome: TurnOutcome, held: RunEnded["held"] = {}) => {
			run.taking = false;
			run.closed = true;
			const now = scheduler.nowMs();
			return this.fromRun(() =>
				this.queued(async () => {
					this.rested(run);
					await this.landed([
						{ kind: "turnEnd", id: ids.newId(), runId: run.id, at: now, outcome, ...held },
						{ kind: "runSettled", runId: run.id, at: now, end: outcome },
					]);
				}),
			);
		};
		const work = async (): Promise<TurnResult> => {
			let ended: RunEnded;
			try {
				ended = await workRun(this.port(run, signal, () => limit?.ended(), answer));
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
				runId: run.id,
				outcome,
				...(outcome === "done" && ended.finish !== undefined ? { finish: ended.finish } : {}),
				...(stopped === undefined ? {} : { stopped }),
				...held,
			};
		};
		const ended = work().finally(() => limit?.clear());
		// Whoever holds it gets the throw; nobody holding it is no fault.
		ended.catch(() => {});
		run.ended = ended;
		// A say that waited for this run's start can join it now.
		this.wake();
		return ended;
	}

	/** This run is no longer the working one. */
	private rested(run: Working): void {
		if (this.working === run) this.working = undefined;
		this.wake();
	}

	/** Tells whoever waits that a run or a compaction was let go. */
	private wake(): void {
		for (const tell of this.resting.splice(0)) tell();
	}

	/** Resolves at the next `wake`. */
	private rest(): Promise<void> {
		return new Promise((resolve) => this.resting.push(resolve));
	}

	/** Adds a message to the working run; the step after the current one sees it. */
	async steer(input: MessageInput): Promise<Steered> {
		const run = this.working;
		if (run === undefined || !run.taking || run.signal.aborted) return { ok: false, refusal: "noRun" };
		const message = input.id ?? this.d.ids.newId();
		const at = this.d.scheduler.nowMs();
		const refusal = await this.command(
			() =>
				run.begun
					? [
							{ ...input, kind: "message", id: message, at },
							{ kind: "messageBound", message, runId: run.id, startsRun: false },
						]
					: "noRun",
			() => run.waiting.push(message),
		);
		return refusal === undefined ? { ok: true, message } : { ok: false, refusal };
	}

	/** Takes back a steered message no step has taken. */
	async withdraw(message: string): Promise<{ ok: true } | Refused> {
		const run = this.working;
		const refusal = await this.command(() => {
			const at = run?.waiting.indexOf(message) ?? -1;
			if (run === undefined || at < 0) return "taken";
			run.waiting.splice(at, 1);
			return [{ kind: "messageWithdrawn", message }];
		});
		return refusal === undefined ? { ok: true } : { ok: false, refusal };
	}

	/** Stops the working run, or a compaction between runs. The call in flight is dropped. */
	interrupt(reason: "person" | "deadline" = "person"): void {
		const run = this.working;
		this.compacting?.stop.abort();
		if (run === undefined || run.closed || run.signal.aborted) return;
		run.stopped = reason;
		run.taking = false;
		run.stop.abort();
		const at = this.d.scheduler.nowMs();
		// The run's next landing reports a failed store.
		void this.command(() => (run.begun ? [{ kind: "stopRequested", runId: run.id, at }] : "noRun")).catch(() => {});
	}

	/** Hides the runs from this message on. The next message deletes them. */
	async rewind(message: string, slots?: Slots): Promise<{ ok: true; rewind: string } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const rewind = this.d.ids.newId();
		const at = this.d.scheduler.nowMs();
		const refusal = await this.between(() => {
			const runs = rewindable(this.thread, message);
			if (runs === null || runs.length === 0) return "nothing";
			return { kind: "rewind", id: rewind, at, entry: message, runs, ...(slots === undefined ? {} : { slots }) };
		});
		return refusal === undefined ? { ok: true, rewind } : { ok: false, refusal };
	}

	/** Undoes the latest rewind. */
	async redo(): Promise<{ ok: true } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const refusal = await this.between(() => {
			const rewind = redoable(this.thread);
			return rewind === null ? "nothing" : { kind: "redo", rewind };
		});
		return refusal === undefined ? { ok: true } : { ok: false, refusal };
	}

	/** Sends a model a summary of what is above this row. The record keeps its rows. The conversation is busy until then. */
	async compactAbove(row: string): Promise<{ ok: true; summary: string } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		this.unbroken();
		const { engine, host, ids, scheduler } = this.d;
		const { sizer, options } = this;
		const stop = new AbortController();
		const { signal } = stop;
		const compacting = { stop, begun: false };
		this.compacting = compacting;
		const made = await this.atRest(() => {
			if (workingRun(this.thread) !== undefined) {
				this.compacting = undefined;
				this.wake();
				return null;
			}
			compacting.begun = true;
			return summaryThrough(
				{ engine, scheduler, ids, tag: options.tag, sizer, signal },
				{
					thread: this.thread,
					row,
					use: options.use,
					compactor: async () => (await host.compactor?.()) ?? null,
				},
			).catch((error: unknown) => ({ ok: false as const, error, rows: [] }));
		});
		if (made === null) return { ok: false, refusal: "busy" };
		const summary = ids.newId();
		const landed: ThreadEvent[] = [...made.rows];
		if (made.ok) {
			const { covers: runs, text, spend } = made;
			const covers = { ...NO_COVER, runs, affectedRuns: runs };
			const at = scheduler.nowMs();
			landed.push({ kind: "summary", id: summary, at, text, covers, ...spend, restored: [], retired: [] });
		}
		await this.queued(async () => {
			this.compacting = undefined;
			this.wake();
			for (const event of landed) await this.landed([event]);
		});
		if (made.ok) return { ok: true, summary };
		if ("error" in made) throw made.error;
		const { refusal, notice } = made;
		return { ok: false, refusal, ...(notice === undefined ? {} : { notice }) };
	}

	/** Undoes the latest `compactAbove`, until the next message. */
	async uncompact(): Promise<{ ok: true } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const refusal = await this.between(() => {
			const summary = uncompactable(this.thread);
			return summary === null ? "nothing" : { kind: "uncompact", summary };
		});
		return refusal === undefined ? { ok: true } : { ok: false, refusal };
	}

	/** Deletes the runs this summary covers. */
	async clearAbove(summary: string): Promise<{ ok: true } | Refused> {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const refusal = await this.between(() =>
			clearable(this.thread, summary) ? { kind: "clear", summary } : "nothing",
		);
		return refusal === undefined ? { ok: true } : { ok: false, refusal };
	}

	/** The rows shown at or above this row as a record of their own; the host stores and opens it. */
	branch(through: string): { ok: true; thread: Thread } | Refused {
		if (this.busy()) return { ok: false, refusal: "busy" };
		const { ids, scheduler } = this.d;
		const thread = branchOf(this.thread, through, { id: ids.newId(), now: scheduler.nowMs() });
		return thread === null ? { ok: false, refusal: "nothing" } : { ok: true, thread };
	}

	/** A command after a failed store gets its error. */
	private busy(): boolean {
		if (this.broken !== undefined) return false;
		return this.working !== undefined || this.compacting !== undefined || workingRun(this.thread) !== undefined;
	}

	private port(
		run: Working,
		signal: AbortSignal,
		ended: () => "deadline" | "caller" | undefined,
		answer: AnswerSpec | undefined,
	): RunPort {
		const { engine, host, scheduler, ids } = this.d;
		return {
			engine,
			host,
			options: run.options,
			fronts: {
				held: () => this.front,
				live: () => {
					this.live ??= frontOf(this.options);
					return this.live;
				},
				hold: (front, seen) => {
					this.front = front;
					if (seen !== undefined) this.reloadsTaken = seen;
				},
				reloading: () => (this.reloads === this.reloadsTaken ? undefined : this.reloads),
				reload: () => this.reload(),
				skills: () => (this.options.pinned ?? []).filter((item) => item.skill !== undefined),
				drop: (skills) => {
					const { pinned = [], ...rest } = this.options;
					const gone = new Set(skills);
					this.use({
						...rest,
						pinned: pinned.filter((item) => item.skill === undefined || !gone.has(item.skill)),
					});
				},
			},
			ids,
			scheduler,
			sizer: this.sizer,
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

	/** Plans its events at its turn, when the record holds everything queued before it. */
	private command(
		plan: () => ThreadEvent[] | ConversationRefusal,
		landing?: () => void,
	): Promise<ConversationRefusal | undefined> {
		return this.queued(() => this.planned(plan, landing));
	}

	private async planned(
		plan: () => ThreadEvent[] | ConversationRefusal,
		landing?: () => void,
	): Promise<ConversationRefusal | undefined> {
		this.unbroken();
		const planned = plan();
		if (typeof planned === "string") return planned;
		this.check(planned);
		landing?.();
		await this.store(planned);
		return undefined;
	}

	/** As `command`, for one between runs. */
	private between(plan: () => ThreadEvent | ConversationRefusal): Promise<ConversationRefusal | undefined> {
		return this.command(() => {
			if (workingRun(this.thread) !== undefined) return "busy";
			const planned = plan();
			return typeof planned === "string" ? planned : [planned];
		});
	}

	/** Changes the working copy, then waits for the host to store it. All or none, back to back. */
	private land(...events: ThreadEvent[]): Promise<void> {
		return this.queued(() => this.landed(events));
	}

	private async landed(events: readonly ThreadEvent[]): Promise<void> {
		this.unbroken();
		this.check(events);
		await this.store(events);
	}

	/** Throws a failed store's error. */
	private unbroken(): void {
		if (this.broken !== undefined) throw this.broken.error;
	}

	private refusalOf(events: readonly ThreadEvent[]): ThreadRefusal | undefined {
		const next = applyEvents(this.thread, events);
		return typeof next === "string" ? next : undefined;
	}

	private check(events: readonly ThreadEvent[]): void {
		const refusal = this.refusalOf(events);
		if (refusal !== undefined)
			throw new Error(`The record refused ${events.map((event) => event.kind).join(", ")}: ${refusal}.`);
	}

	private async store(events: readonly ThreadEvent[]): Promise<void> {
		for (const event of events) {
			const next = applyEvent(this.thread, event);
			if (typeof next === "string") throw new Error(`The record refused ${event.kind}: ${next}.`);
			this.thread = next;
			try {
				await this.d.host.store(event, next);
			} catch (error) {
				this.broken = { error };
				// The run can record nothing more.
				this.working?.stop.abort();
				this.working = undefined;
				if (this.compacting?.begun === false) this.compacting = undefined;
				this.wake();
				throw error;
			}
		}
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
			this.unbroken();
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
			this.unbroken();
			return await act();
		}
	}

	/** Queues what a run made once the outbox is empty, after what the run made before it. */
	private fromRun(queue: () => Promise<void>): Promise<void> {
		const done = this.runSide.then(() => this.atRest(queue));
		this.runSide = done.catch(() => {});
		return done;
	}

	private queued<T>(work: () => Promise<T>): Promise<T> {
		const done = this.outbox.then(work);
		this.outbox = done.then(
			() => {},
			() => {},
		);
		return done;
	}
}

////////////////////////////////
//  Functions & Helpers

function checkable(answer: AnswerSpec | undefined): void {
	const problems = answer === undefined ? [] : answerProblems(answer);
	if (problems.length > 0) throw new Error(`The answer schema cannot be checked. ${problems.join(" ")}`);
}

/** A conversation over a record a host stores. */
export function open(deps: ConversationDeps): Conversation {
	return new Conversation(deps);
}
