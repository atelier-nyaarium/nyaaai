// One run of a conversation: request, step, calls, until an answer with nothing left to do.

import { stringifyJson } from "@nyaaai/contract/json";
import { cappedReminderBlocks } from "@nyaaai/contract/reminder";
import type { ToolAnswer } from "@nyaaai/contract/shapes/conversation";
import type {
	CanonicalRequest,
	Effort,
	NormalizedUsage,
	ReplyPart,
	StepEvent,
	StepResult,
	Turn,
} from "@nyaaai/contract/shapes/step";
import type { StepPart, StepProducer, StepTokens, Thread, ThreadRun } from "@nyaaai/contract/shapes/thread";
import { trimText } from "@nyaaai/contract/text";
import { EFFORTS } from "../effort";
import { failed, failureOf } from "../failure";
import { type Attempt, meteredOf, notice, type RunRoute } from "../lifecycle/lifecycle";
import { runEffort } from "../models/view";
import { answerCorrection, historySummary, notRun, parkedResult } from "../prompts";
import type { Candidates, Resolved, Routes } from "../provider/resolver";
import { finalText, type ReplyCall, replyCalls, replyText, StepAssembler } from "../step";
import { visibleFilesOf } from "../thread/effects";
import { callKey, knownEntries, runOf } from "../thread/entries";
import { readTurns, turnsOf } from "../thread/fold";
import { stepCost, wantsLongCache } from "../usage/cost";
import { checkedAnswer } from "./answer";
import { promptChars } from "./budget";
import { type Fitted, fittedHistory } from "./compaction";
import {
	cacheLifetimeMs,
	coldReason,
	type Front,
	fixedFingerprint,
	frontFingerprint,
	frontRecord,
	historyShape,
} from "./front";
import { asked, endedAs, type RunEnded, type RunPort, refused, STOPPED } from "./port";
import { checkedInput, type Tool } from "./tools";

////////////////////////////////
//  Interfaces & Types

/** What a request came to. */
type Came<T> = { value: T } | { error: unknown };

interface Watched<T> {
	/** Resolves once something came. */
	done: Promise<void>;
	/** What came, if anything has. */
	came(): Came<T> | undefined;
}

/** One call of a group: asked of the host, or answered by the engine. */
interface Member {
	index: number;
	/** The call's id, when the host was asked. */
	id?: string;
	asked?: Watched<ToolAnswer>;
	/** The engine's answer: a refusal, or a parking call's. */
	own?: ToolAnswer;
	/** What a parking call asks. */
	question?: string;
}

/** How a step's calls ended. */
type CallsEnded = { kind: "ran" | "stopped" } | { kind: "parked"; question: string };

////////////////////////////////
//  Constants

const PARKED: ToolAnswer = { status: "ok", result: { text: parkedResult, isError: false } };

const NOT_RUN: ToolAnswer = { status: "cancelled", result: { text: notRun, isError: true } };

/** Corrections a run may spend on its answer. */
const MAX_CORRECTIONS = 2;

////////////////////////////////
//  Functions & Helpers

/** Step rows a run holds. */
export function stepsOf(thread: Thread, runId: string): number {
	return knownEntries(thread).filter((entry) => entry.kind === "step" && entry.runId === runId).length;
}

function producerOf(route: Resolved, host?: string): StepProducer {
	return {
		entry: route.entry.id,
		label: route.entry.label,
		kind: route.kind.kind,
		...(route.entry.plan === undefined ? {} : { plan: route.entry.plan }),
		model: route.binding.id,
		...(host === undefined ? {} : { host }),
	};
}

function storedParts(parts: readonly ReplyPart[]): StepPart[] {
	return parts.map((part) =>
		part.kind === "call"
			? {
					kind: "call",
					index: part.index,
					...(part.wireId === "" ? {} : { wireId: part.wireId }),
					tool: part.name,
					arguments: part.argumentsText,
				}
			: part,
	);
}

function tokensOf(usage: NormalizedUsage | undefined): { tokens?: StepTokens } {
	if (usage === undefined) return {};
	const { input, output, cached } = usage;
	return { tokens: { input, output, ...(cached === undefined ? {} : { cached }) } };
}

function carriesThoughts(history: readonly Turn[]): boolean {
	return history.some((turn) => turn.role === "step" && turn.parts.some((part) => part.kind === "thought"));
}

function effortOf(run: ThreadRun | undefined): Effort | undefined {
	return EFFORTS.find((each) => each === run?.effort);
}

/** A billed request that failed, as a usage row. */
async function landFailed(
	p: RunPort,
	id: string,
	route: Resolved,
	error: unknown,
	billed: StepAssembler["billed"],
): Promise<void> {
	const owed = failureOf(error)?.billed;
	const usage = billed?.usage ?? owed?.usage;
	const provider = billed?.host ?? owed?.host;
	const generation = billed?.generationId ?? owed?.generationId;
	if (usage === undefined && generation === undefined) return;
	await p.land({
		kind: "usage",
		id,
		runId: p.runId,
		at: p.scheduler.nowMs(),
		...tokensOf(usage),
		cost: stepCost(usage, route.view, wantsLongCache(p.options.tag, route.view)),
		model: route.key,
		...(provider === undefined ? {} : { provider }),
		...(generation === undefined ? {} : { generation }),
		purpose: "failed",
	});
}

/** One step, retried whole until an attempt has output. */
function streamStep(
	p: RunPort,
	run: RunRoute,
	stepId: string,
	routes: Routes,
	requestOf: (route: Resolved) => CanonicalRequest,
): Promise<Attempt<StepResult>> {
	const { runId, signal } = p;
	let assembler = new StepAssembler();
	let attempt = 0;
	return run.run(
		routes,
		{
			tag: p.options.tag,
			signal,
			ended: () => p.ended(),
			send: async (route, firstToken) => {
				assembler = new StepAssembler();
				attempt++;
				const producer = producerOf(route);
				let events: AsyncIterator<StepEvent> | undefined;
				try {
					for (;;) {
						// The first pull starts the request.
						const pulled = await asked(p, () => {
							events ??= route.transport
								.stream(route.codec, requestOf(route), signal)
								[Symbol.asyncIterator]();
							return events.next();
						});
						if (pulled === undefined) throw signal.reason;
						if (pulled.value.done === true) break;
						const event = pulled.value.value;
						if (assembler.add(event))
							await p.tell({
								kind: "stepSnapshot",
								runId,
								stepId,
								attempt,
								producer,
								parts: storedParts(assembler.snapshot),
							});
						if (assembler.outputSeen) firstToken();
					}
					const result = assembler.result();
					if (result.finish === "error") throw failed("stream", "The provider ended the step.");
					const cut = result.finish === "length" || result.finish === "content_filter";
					if (!cut && trimText(replyText(result)).length === 0 && replyCalls(result).length === 0)
						throw failed("empty", "The reply was empty.");
					return result;
				} catch (error) {
					// A stopped stream is let go; what it does next is dropped.
					void events?.return?.(undefined).catch(() => {});
					await landFailed(p, `${stepId}/${attempt}`, route, error, assembler.billed);
					// A failed attempt's partial output is void.
					const reset = await p.quiet(() => assembler.outputSeen && !signal.aborted);
					if (reset) await p.tell({ kind: "attemptReset", runId, stepId, attempt });
					throw error;
				}
			},
			read: meteredOf,
			billed: () => assembler.billed,
		},
		{
			fresh: () => !assembler.outputSeen,
			// The run's next request reports a failed store.
			onRetry: (tries, waitMs, status) => {
				void p.tell({ kind: "retry", runId, attempt: tries, waitMs, status }).catch(() => {});
			},
			onWait: (waiting) => {
				void p
					.tell(waiting === null ? { kind: "released", runId } : { kind: "held", runId, waiting })
					.catch(() => {});
			},
			onSkip: (skip) => {
				void p
					.land({
						kind: "skipped",
						id: `${stepId}/${attempt}/${skip.entry}`,
						runId,
						at: p.scheduler.nowMs(),
						stepId,
						...skip,
					})
					.catch(() => {});
			},
		},
	);
}

/** A parking call's question: its input's own, or the whole input. */
function questionOf(input: unknown): string {
	const asked = (input as { question?: unknown } | null)?.question;
	return typeof asked === "string" ? asked : stringifyJson(input);
}

/** Asks now and keeps what comes. Never rejects. */
function watched<T>(request: () => Promise<T>): Watched<T> {
	let came: Came<T> | undefined;
	let answer: Promise<T>;
	try {
		answer = request();
	} catch (error) {
		answer = Promise.reject(error);
	}
	const done = answer.then(
		(value) => {
			came = { value };
		},
		(error) => {
			came = { error };
		},
	);
	return { done, came: () => came };
}

/** Resolves when the work does, or at the stop. */
function orStop(signal: AbortSignal, work: Promise<unknown>): Promise<void> {
	if (signal.aborted) return Promise.resolve();
	return new Promise<void>((resolve) => {
		const stop = () => resolve();
		signal.addEventListener("abort", stop, { once: true });
		void work.then(() => {
			signal.removeEventListener("abort", stop);
			resolve();
		});
	});
}

/**
 * Runs a step's calls. Neighbours that run concurrently are asked together, in index order; any other call runs
 * alone. The group waits for every member or the stop, then is judged once at rest: each answer that is there
 * lands in index order, and a member the stop cut off is cancelled. A parking call is the engine's to answer; the calls
 * after it are not asked.
 */
async function runCalls(
	p: RunPort,
	stepId: string,
	calls: readonly ReplyCall[],
	tools: ReadonlyMap<string, Tool>,
): Promise<CallsEnded> {
	const { runId, signal } = p;
	const together = (call: ReplyCall | undefined) => {
		const listing = call === undefined ? undefined : tools.get(call.name)?.listing;
		return listing?.concurrent === true && listing.parks !== true;
	};
	/** Asks the host now, or holds the engine's answer. */
	const one = (call: ReplyCall): Member => {
		const tool = tools.get(call.name);
		const checked = checkedInput(tool, call.name, call.argumentsText);
		if (!checked.ok) return { index: call.index, own: checked.answer };
		if (tool?.listing.parks === true)
			return { index: call.index, own: PARKED, question: questionOf(checked.input) };
		const id = callKey(stepId, call.index);
		const asked = watched(() =>
			p.host.call({ id, runId, stepId, index: call.index, tool: call.name, input: checked.input }, signal),
		);
		return { index: call.index, id, asked };
	};
	let at = 0;
	while (at < calls.length) {
		const group = await p.quiet(() => {
			const members: Member[] = [];
			while (at < calls.length && !signal.aborted) {
				const call = calls[at] as ReplyCall;
				members.push(one(call));
				at++;
				if (!together(call) || !together(calls[at])) break;
			}
			return members;
		});
		if (group.length === 0) return { kind: "stopped" };
		await orStop(signal, Promise.all(group.map((member) => member.asked?.done)));
		const judged = await p.quiet(() => ({
			live: !signal.aborted,
			came: group.map((member) => member.asked?.came()),
		}));
		let failure: { error: unknown } | undefined;
		for (const [offset, member] of group.entries()) {
			const came = judged.came[offset];
			const answer = member.own ?? (came !== undefined && "value" in came ? came.value : undefined);
			if (answer !== undefined)
				await p.land({ kind: "toolResult", runId, stepId, index: member.index, ...answer });
			// A failure after the stop is the host letting go.
			else if (judged.live && came !== undefined) failure ??= came as { error: unknown };
			else if (member.id !== undefined) await p.tell({ kind: "toolCancelled", id: member.id });
		}
		if (failure !== undefined) throw failure.error;
		if (!judged.live) return { kind: "stopped" };
		const question = group.at(-1)?.question;
		if (question !== undefined) {
			for (const { index } of calls.slice(at))
				await p.land({ kind: "toolResult", runId, stepId, index, ...NOT_RUN });
			return { kind: "parked", question };
		}
	}
	return { kind: "ran" };
}

/** A fitted rotation also forces a cold point. */
async function frontedHistory(
	p: RunPort,
	run: RunRoute,
	candidates: Candidates,
	fixed: { fingerprint: string; lifetimeMs: number },
	schema: Pick<CanonicalRequest, "schema">,
): Promise<{ front: Front; fitted: Fitted }> {
	const charsOf = (front: Front) =>
		promptChars({ system: [...front.system], history: [], tools: [...front.tools], ...schema });
	const { record, shape } = await p.quiet(() => ({
		record: frontRecord(p.thread()),
		shape: historyShape(p.thread()),
	}));
	const held = p.fronts.held();
	const live = p.fronts.live();
	const heldHash = held === undefined ? undefined : frontFingerprint(held, fixed.fingerprint);
	const reloaded = p.fronts.reloading();
	let cold = coldReason({
		...record,
		now: p.scheduler.nowMs(),
		fixed: fixed.fingerprint,
		held: heldHash,
		live: frontFingerprint(live, fixed.fingerprint),
		reload: reloaded !== undefined,
	});
	let front = cold === undefined && held !== undefined && heldHash === record.standing?.hash ? held : live;
	let fitted = await fittedHistory(p, run, candidates, front.listed, charsOf(front), cold !== undefined);
	if ("ended" in fitted) return { front, fitted };
	if (cold === undefined && (await p.quiet(() => historyShape(p.thread()))) !== shape) {
		cold = "rewritten";
		front = live;
		fitted = await fittedHistory(p, run, candidates, front.listed, charsOf(front), true);
		if ("ended" in fitted) return { front, fitted };
	}
	p.fronts.hold(front, reloaded);
	if (cold !== undefined)
		await p.land({
			kind: "frontSent",
			id: p.ids.newId(),
			runId: p.runId,
			at: p.scheduler.nowMs(),
			front: frontFingerprint(front, fixed.fingerprint),
			fixed: fixed.fingerprint,
			history: await p.quiet(() => historyShape(p.thread())),
			lifetimeMs: fixed.lifetimeMs,
		});
	return { front, fitted };
}

/** Works a started run to its end. The caller records how it ended. */
export async function workRun(p: RunPort): Promise<RunEnded> {
	const { options, runId } = p;
	const { model, session, effort } = await p.quiet(() => {
		const thread = p.thread();
		const own = runOf(thread, runId);
		return { model: own?.model, session: thread.branchedFrom?.root ?? thread.id, effort: effortOf(own) };
	});
	const schema = p.answer === undefined ? {} : { schema: { name: p.answer.name, json: p.answer.schema } };
	const cacheOf = (view: Resolved["view"]): CanonicalRequest["cache"] =>
		options.uncached === true
			? { kind: "none" }
			: {
					kind: view.cache ?? view.row.cache,
					...(wantsLongCache(options.tag, view) ? { ttl: "1h" as const } : {}),
				};
	const run = p.engine.lifecycle.begin();
	let steps = await p.quiet(() => stepsOf(p.thread(), runId));
	let taken = 0;
	let corrections = 0;
	/** Steps whose thoughts a host refused. */
	const bare = new Set<string>();

	if (model === undefined) return endedAs(p, notice("noModel"));
	for (;;) {
		const resolved = await asked(p, () => p.engine.resolver.routes(model, options.use));
		if (resolved === undefined) return STOPPED;
		const routes = resolved.value;
		if (!routes.ok) return endedAs(p, { kind: "notice", notice: refused(routes) });

		const [primary] = routes.candidates;
		const cache = cacheOf(primary.view);
		const lifetimeMs = cacheLifetimeMs(cache);
		const fixed = {
			fingerprint: fixedFingerprint({ model: primary.binding.id, cache, ...schema }, primary.key, lifetimeMs),
			lifetimeMs,
		};
		const { front, fitted } = await frontedHistory(p, run, routes.candidates, fixed, schema);
		if ("ended" in fitted) return fitted.ended;
		const { history, floatingChars } = fitted;
		const { system, tools, listed } = front;
		const elided = new Set(history.covers.elided);
		const runs = history.runs.map((each) => ({
			...each,
			steps: each.steps.map((step) => (bare.has(step.id) ? { ...step, thoughtsRetired: true as const } : step)),
		}));
		const turns = [...readTurns(history.restored), ...turnsOf(runs, elided)];
		const seen = await asked(p, () => p.host.seen(runId, visibleFilesOf(history.runs, elided, history.restored)));
		if (seen === undefined) return STOPPED;
		const noted = await asked(p, () => p.host.state(runId));
		if (noted === undefined) return STOPPED;
		const state = cappedReminderBlocks(noted.value, floatingChars);

		const shared = {
			system: [...system],
			...(history.summary === undefined || history.summary.text.length === 0
				? {}
				: { summary: historySummary({ summary: history.summary.text }) }),
			history: turns,
			...(state === "" ? {} : { state }),
			...(tools.length > 0 ? { tools: [...tools] } : {}),
			...schema,
		};
		const requestOf = (route: Resolved): CanonicalRequest => {
			const { view } = route;
			const served = runEffort(view, effort);
			return {
				model: route.binding.id,
				...shared,
				...(served === undefined ? {} : { effort: served }),
				cache: cacheOf(view),
				session,
				zdrOnly: route.zdrOnly,
			};
		};
		steps++;
		taken++;
		const stepId = `${runId}.${steps}`;
		await p.tell({ kind: "stepStarted", runId, stepId, model });

		const streamed = await streamStep(p, run, stepId, routes, requestOf);
		// A host refused thought state another host made: once more without it.
		if (!streamed.ok && streamed.failure?.category === "replayRejected" && carriesThoughts(turns)) {
			for (const each of runs) for (const step of each.steps) bare.add(step.id);
			taken--;
			continue;
		}
		if (!streamed.ok) return endedAs(p, streamed.outcome);

		const { value: result, route } = streamed;
		if (result.usage !== undefined) p.estimator.observe(promptChars(shared), result.usage.input);
		const generation = result.serving.generationId;
		await p.land({
			kind: "stepEnded",
			id: stepId,
			runId,
			at: p.scheduler.nowMs(),
			producer: producerOf(route, result.serving.host),
			parts: storedParts(result.parts),
			finish: result.finish,
			...tokensOf(result.usage),
			cost: stepCost(result.usage, route.view, wantsLongCache(options.tag, route.view)),
			...(generation === undefined ? {} : { generation }),
		});

		if (result.finish === "length") return endedAs(p, notice("outputCut"));
		if (result.finish === "content_filter") return endedAs(p, notice("refused", undefined, route));
		const calls = replyCalls(result);
		const ended = await runCalls(p, stepId, calls, listed);
		if (ended.kind === "stopped") return STOPPED;
		if (ended.kind === "parked") {
			await p.quiet(() => p.closing());
			return { outcome: "parked", held: { question: ended.question } };
		}
		const last = finalText(result);
		const checked = calls.length === 0 && p.answer !== undefined ? checkedAnswer(p.answer, last) : undefined;
		const issues = checked?.ok === false ? checked.issues : undefined;
		const next = await p.quiet((): RunEnded | (() => Promise<void>) => {
			if (p.signal.aborted) return STOPPED;
			const corrects = issues !== undefined && corrections < MAX_CORRECTIONS;
			// A message the cap leaves untaken trails the run.
			const more = calls.length > 0 || p.waiting() > 0 || corrects;
			if (more && options.stepCap !== undefined && taken >= options.stepCap) {
				p.capped();
				return STOPPED;
			}
			const joined = p.take(stepId);
			if (calls.length > 0 || joined.taken.length > 0) return joined.land;
			if (corrects) {
				corrections++;
				return () => p.correct(answerCorrection({ issues: issues.join("\n") }), stepId);
			}
			p.closing();
			if (issues !== undefined) return { outcome: "schemaFailed", held: { issues, last } };
			const held = checked?.ok === true ? { held: { answer: checked.answer } } : {};
			return { outcome: "done", finish: result.finish, ...held };
		});
		if (typeof next !== "function") return next;
		await next();
	}
}
