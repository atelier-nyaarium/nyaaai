import { ask } from "@nyaaai/agentic/conversation/ask";
import { type Conversation, open, type Sent } from "@nyaaai/agentic/conversation/conversation";
import { composeEngine } from "@nyaaai/agentic/engine";
import { applyEvents } from "@nyaaai/agentic/thread/apply";
import type { Fetch } from "@nyaaai/contract/fetch";
import { countedIds, type Ids } from "@nyaaai/contract/id";
import { parseJson } from "@nyaaai/contract/json";
import { z } from "@nyaaai/contract/shape";
import {
	AnswerSpec,
	CompactionModel,
	ConversationOptions,
	ConversationRefusal,
	LiveFrame,
	MessageInput,
	PromptSection,
	ToolAnswer,
	ToolCall,
	TurnResult,
} from "@nyaaai/contract/shapes/conversation";
import { VisibleFile } from "@nyaaai/contract/shapes/history";
import { ModelUse } from "@nyaaai/contract/shapes/model";
import { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { Effort, HeaderList } from "@nyaaai/contract/shapes/step";
import { Slots, Thread } from "@nyaaai/contract/shapes/thread";
import { ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { CallTag } from "@nyaaai/contract/shapes/usage";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { type FakeScheduler, fakeScheduler, TimerWheel } from "@nyaaai/testkit/scheduler";
import { type ScriptedExchange, scriptedFetch } from "@nyaaai/testkit/scriptedFetch";
import {
	scriptedEntryKeys,
	scriptedModelRegistry,
	scriptedProviderList,
	scriptedUsageSink,
} from "@nyaaai/testkit/scriptedPorts";
import { conversationCases } from "../caseSources/conversation";
import { compactionCases } from "../caseSources/conversationCompaction";
import { hostCases } from "../caseSources/conversationHost";
import { EMPTY } from "../caseSources/threadKit";
import { rowFor, stubbedKinds } from "./engineKit";
import { plantedAll, storedKey } from "./keyKit";

////////////////////////////////
//  Shapes

/** One request's reply. */
const ConversationReply = z.object({ status: z.int(), headers: HeaderList, chunks: z.array(z.string()) });

/** What the engine runs on. */
const SCRIPTED = {
	startMs: z.int(),
	entries: z.array(ProviderEntry),
	/** The store's answers by entry id. */
	keys: z.record(z.string(), storedKey()),
	/** The registry's rows, by key. */
	rows: z.array(z.string()),
	/** Prompt tokens by row key. */
	promptLimits: z.record(z.string(), z.int()).exactOptional(),
	/** What the network answers, in order. */
	exchanges: z.array(ConversationReply),
};
const Scripted = z.object(SCRIPTED);

/** The nth crossing of one thing, counted from 1. */
const ConversationWhen = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("store"), event: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("tool"), tool: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("state"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("seen"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("compactor"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("live"), frame: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("request"), nth: z.int().min(1) }),
]);

/** What the host does: a step from outside, awaited, or a hook's from inside a callback, never awaited there. */
const ConversationAction = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("send"),
		message: MessageInput,
		deadlineMs: z.int().min(0).exactOptional(),
		answer: AnswerSpec.exactOptional(),
		runId: z.string().exactOptional(),
		slots: Slots.exactOptional(),
	}),
	z.object({ kind: z.literal("apply"), events: z.array(ThreadEvent) }),
	z.object({ kind: z.literal("use"), options: ConversationOptions }),
	z.object({ kind: z.literal("interrupt"), reason: z.enum(["person", "deadline"]) }),
	z.object({ kind: z.literal("steer"), message: MessageInput }),
	/** The last steered message. */
	z.object({ kind: z.literal("withdraw") }),
	z.object({ kind: z.literal("advance"), ms: z.int().min(0) }),
	z.object({ kind: z.literal("rewind"), message: z.string(), slots: Slots.exactOptional() }),
	z.object({ kind: z.literal("redo") }),
	z.object({ kind: z.literal("clearAbove"), row: z.string() }),
	z.object({ kind: z.literal("compactAbove"), row: z.string() }),
	/** The last cut made. */
	z.object({ kind: z.literal("uncut") }),
	z.object({ kind: z.literal("branch"), through: z.string() }),
]);

const ConversationHook = z.object({ when: ConversationWhen, do: ConversationAction });

/** The host's answer at a crossing: thrown at once, rejected, or never given. No fault at a frame, a request or a hung store. */
const ConversationFault = z.object({ when: ConversationWhen, fault: z.enum(["throw", "reject", "hang"]) });

/** One thing that crossed the conversation's edge. */
const ConversationCrossing = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("store"), event: ThreadEvent }),
	z.object({ kind: z.literal("state"), runId: z.string() }),
	z.object({ kind: z.literal("tool"), call: ToolCall }),
	z.object({ kind: z.literal("seen"), runId: z.string(), files: z.array(VisibleFile) }),
	z.object({ kind: z.literal("compactor") }),
	z.object({ kind: z.literal("live"), frame: LiveFrame }),
	/** The JSON body sent. */
	z.object({ kind: z.literal("request"), url: z.string(), body: z.unknown() }),
]);
type Crossing = z.infer<typeof ConversationCrossing>;

/** Where a host fault was made. */
const FaultAt = z.enum(["store", "tool", "state", "seen", "compactor"]);
type FaultAt = z.infer<typeof FaultAt>;

/** What a step or an action answered. */
const ConversationAnswer = z.object({
	action: z.enum([
		"send",
		"apply",
		"use",
		"interrupt",
		"steer",
		"withdraw",
		"advance",
		"rewind",
		"redo",
		"clearAbove",
		"compactAbove",
		"uncut",
		"branch",
	]),
	result: TurnResult.exactOptional(),
	/** A steered message's id. */
	message: z.string().exactOptional(),
	/** A rewind's or a cut's id. */
	id: z.string().exactOptional(),
	branch: Thread.exactOptional(),
	refusal: ConversationRefusal.exactOptional(),
	/** What the record refused of an apply. */
	recordRefusal: ThreadRefusal.exactOptional(),
	/** The refusal's notice, by kind. */
	notice: z.string().exactOptional(),
	/** The wheel after an advance. */
	nowMs: z.int().exactOptional(),
	/** The host fault it threw, or `other`. */
	threw: z.enum([...FaultAt.options, "other"]).exactOptional(),
});
type Answer = z.infer<typeof ConversationAnswer>;

////////////////////////////////
//  Constants

const UTF8 = new TextEncoder();

////////////////////////////////
//  Classes

/** A failure the scripted host made. */
class HostFault extends Error {
	constructor(readonly at: FaultAt) {
		super(`The host failed at ${at}.`);
	}
}

////////////////////////////////
//  Functions & Helpers

/** The host's answer, or the fault set for it. */
function answered<T>(
	at: FaultAt,
	fault: z.infer<typeof ConversationFault>["fault"] | undefined,
	value: () => Promise<T>,
) {
	if (fault === "throw") throw new HostFault(at);
	if (fault === "reject") return Promise.reject(new HostFault(at));
	if (fault === "hang") return new Promise<T>(() => {});
	return value();
}

function exchangeOf(held: z.infer<typeof ConversationReply>): ScriptedExchange {
	return {
		status: held.status,
		headers: held.headers,
		chunks: held.chunks.map((text) => ({ bytes: UTF8.encode(text) })),
	};
}

/** The real engine over the scripted parts. `sent` is told each request; `close` ends it. */
function scriptedEngine(
	held: z.infer<typeof Scripted>,
	scheduler: FakeScheduler,
	sent: (url: string, body: unknown) => void,
) {
	const played = scriptedFetch(held.exchanges.map(exchangeOf), scheduler);
	const fetch: Fetch = (request, signal) => {
		sent(request.url, request.body === undefined ? null : (parseJson(request.body) ?? request.body));
		return played.fetch(request, signal);
	};
	const registry = scriptedModelRegistry(held.rows.map(rowFor));
	const engine = composeEngine({
		list: scriptedProviderList(held.entries),
		keys: scriptedEntryKeys(plantedAll(held.keys, held.entries)),
		registry,
		usage: scriptedUsageSink(),
		scheduler,
		// The engine's scheduler replaces this one.
		kindDeps: () => ({
			fetch,
			scheduler: fakeScheduler(new TimerWheel(0)),
			log: () => {},
			userAgent: "cases/1.0",
		}),
		zdrOnly: () => true,
		ids: countedIds("gate-"),
		kinds: stubbedKinds(
			registry.rows,
			() => ({ kind: "ok" }),
			undefined,
			new Map(Object.entries(held.promptLimits ?? {})),
		),
	});
	const close = () => {
		engine.dispose();
		if (played.waited() > 0) throw new Error("two requests reached the network at once");
	};
	return { engine, close };
}

const threwOf = (error: unknown): NonNullable<Answer["threw"]> => (error instanceof HostFault ? error.at : "other");

function sentOf(sent: Sent): Answer {
	return sent.ok ? { action: "send", result: sent.result } : { action: "send", refusal: sent.refusal };
}

/** The thing a crossing counts as, for hooks. */
function thingOf(crossing: Crossing): string {
	switch (crossing.kind) {
		case "store":
			return `store ${crossing.event.kind}`;
		case "tool":
			return `tool ${crossing.call.tool}`;
		case "live":
			return `live ${crossing.frame.kind}`;
		default:
			return crossing.kind;
	}
}

function thingWhen(when: z.infer<typeof ConversationWhen>): string {
	switch (when.kind) {
		case "store":
			return `store ${when.event}`;
		case "tool":
			return `tool ${when.tool}`;
		case "live":
			return `live ${when.frame}`;
		default:
			return when.kind;
	}
}

////////////////////////////////
//  Group

export const conversation = caseGroup("conversation", {
	shapes: {
		ConversationReply,
		ConversationWhen,
		ConversationAction,
		ConversationHook,
		ConversationFault,
		ConversationCrossing,
		ConversationAnswer,
	},
	kinds: {
		/** A conversation on scripted ports and the wheel; everything that crossed its edge, in order. */
		run: kind(
			z.object({
				...SCRIPTED,
				/** Replayed onto an empty record. */
				thread: z.object({
					id: z.string(),
					model: z.string().exactOptional(),
					effort: z.string().exactOptional(),
					events: z.array(ThreadEvent),
				}),
				options: ConversationOptions,
				idPrefix: z.string(),
				host: z.object({
					/** By tool name, in order. */
					answers: z.record(z.string(), z.array(ToolAnswer)),
					/** In order; null after. */
					states: z.array(z.string().nullable()),
					/** Its answer each time. Absent: the host has no such method. */
					compactor: CompactionModel.nullable().exactOptional(),
				}),
				steps: z.array(ConversationAction).min(1),
				hooks: z.array(ConversationHook),
				faults: z.array(ConversationFault).exactOptional(),
			}),
			z.object({
				trace: z.array(ConversationCrossing),
				/** In the order started. */
				results: z.array(ConversationAnswer),
				thread: Thread,
			}),
			async (input) => {
				const wheel = new TimerWheel(input.startMs);
				const scheduler = fakeScheduler(wheel);
				const trace: Crossing[] = [];
				const { engine, close } = scriptedEngine(input, scheduler, (url, body) => {
					cross({ kind: "request", url, body });
				});

				const counted = countedIds(input.idPrefix);
				let minted = 0;
				let last = "";
				const ids: Ids = {
					newId: () => {
						minted += 1;
						last = counted.newId();
						return last;
					},
				};

				const { id, model, effort, events } = input.thread;
				const start = applyEvents(
					{
						...EMPTY,
						id,
						...(model === undefined ? {} : { model }),
						...(effort === undefined ? {} : { effort }),
					},
					events,
				);
				if (typeof start === "string") throw new Error(`The start record refused: ${start}.`);

				const faults = input.faults ?? [];
				for (const { when, fault } of faults)
					if (when.kind === "live" || when.kind === "request" || (when.kind === "store" && fault === "hang"))
						throw new Error(`No ${fault} fault at ${when.kind}.`);

				const results: Array<Answer | undefined> = [];
				const pending: Array<Promise<void>> = [];
				let steered: string | undefined;
				let cut: string | undefined;
				let held: Conversation | undefined;
				const talk = (): Conversation => {
					if (held === undefined) throw new Error("No conversation yet.");
					return held;
				};

				/** Starts an action at once; its answer fills its place when it settles. */
				const begin = (action: z.infer<typeof ConversationAction>) => {
					const place = results.length;
					results.push(undefined);
					let made: Promise<Answer>;
					try {
						switch (action.kind) {
							case "send":
								made = talk()
									.send(action.message, {
										...(action.deadlineMs === undefined ? {} : { deadlineMs: action.deadlineMs }),
										...(action.answer === undefined ? {} : { answer: action.answer }),
										...(action.runId === undefined ? {} : { runId: action.runId }),
										...(action.slots === undefined ? {} : { slots: action.slots }),
									})
									.then(sentOf);
								break;
							case "apply":
								made = talk()
									.apply(...action.events)
									.then((out) => {
										if (out.ok) return { action: "apply" };
										return out.refusal === "busy"
											? { action: "apply", refusal: out.refusal }
											: { action: "apply", recordRefusal: out.refusal };
									});
								break;
							case "use":
								talk().use(action.options);
								made = Promise.resolve({ action: "use" });
								break;
							case "steer": {
								const before = minted;
								made = talk()
									.steer(action.message)
									.then((steer) =>
										steer.ok
											? { action: "steer", message: steer.message }
											: { action: "steer", refusal: steer.refusal },
									);
								if (minted > before) steered = last;
								break;
							}
							case "withdraw":
								made = talk()
									.withdraw(steered ?? "")
									.then((out) =>
										out.ok ? { action: "withdraw" } : { action: "withdraw", refusal: out.refusal },
									);
								break;
							case "interrupt":
								talk().interrupt(action.reason);
								made = Promise.resolve({ action: "interrupt" });
								break;
							case "advance":
								wheel.advance(action.ms);
								made = Promise.resolve({ action: "advance", nowMs: wheel.nowMs() });
								break;
							case "rewind":
								made = talk()
									.rewind(action.message, action.slots)
									.then((out) =>
										out.ok
											? { action: "rewind", id: out.rewind }
											: { action: "rewind", refusal: out.refusal },
									);
								break;
							case "redo":
								made = talk()
									.redo()
									.then((out) =>
										out.ok ? { action: "redo" } : { action: "redo", refusal: out.refusal },
									);
								break;
							case "clearAbove":
								made = talk()
									.clearAbove(action.row)
									.then((out) => {
										if (!out.ok) return { action: "clearAbove", refusal: out.refusal };
										cut = out.cut;
										return { action: "clearAbove", id: out.cut };
									});
								break;
							case "compactAbove":
								made = talk()
									.compactAbove(action.row)
									.then((out) => {
										if (!out.ok)
											return {
												action: "compactAbove",
												refusal: out.refusal,
												...(out.notice === undefined ? {} : { notice: out.notice.kind }),
											};
										cut = out.cut;
										return { action: "compactAbove", id: out.cut };
									});
								break;
							case "uncut":
								made = talk()
									.uncut(cut ?? "")
									.then((out) =>
										out.ok ? { action: "uncut" } : { action: "uncut", refusal: out.refusal },
									);
								break;
							case "branch":
								made = Promise.resolve(talk().branch(action.through)).then((answer) =>
									answer.ok
										? { action: "branch" as const, branch: answer.thread }
										: { action: "branch" as const, refusal: answer.refusal },
								);
								break;
						}
					} catch (error) {
						made = Promise.reject(error);
					}
					const settled = made.then(
						(answer) => {
							results[place] = answer;
						},
						(error) => {
							results[place] = { action: action.kind, threw: threwOf(error) };
						},
					);
					pending.push(settled);
					return settled;
				};

				/** Records the crossing, starts its hooks, and answers the fault set for it. */
				const counts = new Map<string, number>();
				const cross = (crossing: Crossing) => {
					trace.push(crossing);
					const thing = thingOf(crossing);
					const nth = (counts.get(thing) ?? 0) + 1;
					counts.set(thing, nth);
					for (const hook of input.hooks)
						if (hook.when.nth === nth && thingWhen(hook.when) === thing) void begin(hook.do);
					return faults.find(({ when }) => when.nth === nth && thingWhen(when) === thing)?.fault;
				};

				const answers = new Map(Object.entries(input.host.answers).map(([name, each]) => [name, [...each]]));
				const states = [...input.host.states];
				const { compactor } = input.host;
				held = open({
					engine,
					scheduler,
					ids,
					thread: start,
					options: input.options,
					host: {
						store: (event) => answered("store", cross({ kind: "store", event }), async () => {}),
						state: (runId) =>
							answered("state", cross({ kind: "state", runId }), async () => states.shift() ?? null),
						call: (call, signal) =>
							answered("tool", cross({ kind: "tool", call }), async () => {
								// A real host answers nothing once stopped.
								if (signal.aborted) throw new Error("The call was stopped.");
								const answer = answers.get(call.tool)?.shift();
								if (answer === undefined) throw new Error(`The host holds no answer for ${call.tool}.`);
								return answer;
							}),
						seen: (runId, files) =>
							answered("seen", cross({ kind: "seen", runId, files: [...files] }), async () => {}),
						...(compactor === undefined
							? {}
							: {
									compactor: () =>
										answered("compactor", cross({ kind: "compactor" }), async () => compactor),
								}),
						live: (frame) => {
							cross({ kind: "live", frame });
						},
					},
				});

				for (const step of input.steps) await begin(step);
				for (let done = 0; done < pending.length; done++) await pending[done];
				close();
				return {
					trace,
					results: results.map((answer) => {
						if (answer === undefined) throw new Error("An action never settled.");
						return answer;
					}),
					thread: talk().current(),
				};
			},
		),
		/** One question to a model. */
		ask: kind(
			z.object({
				...SCRIPTED,
				idPrefix: z.string(),
				question: z.object({
					model: z.string(),
					effort: Effort.exactOptional(),
					use: ModelUse,
					tag: CallTag,
					system: z.array(PromptSection),
					text: z.string(),
					answer: AnswerSpec.exactOptional(),
					deadlineMs: z.int().min(0).exactOptional(),
				}),
			}),
			z.object({
				/** The JSON bodies sent, in order. */
				requests: z.array(z.unknown()),
				result: TurnResult,
				thread: Thread,
			}),
			async (input) => {
				const scheduler = fakeScheduler(new TimerWheel(input.startMs));
				const requests: unknown[] = [];
				const { engine, close } = scriptedEngine(input, scheduler, (_url, body) => requests.push(body));
				const asked = await ask({ engine, scheduler, ids: countedIds(input.idPrefix) }, input.question);
				close();
				return { requests, ...asked };
			},
		),
	},
	sources: casesFor("conversation", conversationCases, compactionCases, hostCases),
});
