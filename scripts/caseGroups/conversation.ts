import { ask, type QuestionTools } from "@nyaaai/agentic/conversation/ask";
import {
	type Conversation,
	type ConversationHost,
	open,
	type Said,
	type Sent,
} from "@nyaaai/agentic/conversation/conversation";
import { answersItself } from "@nyaaai/agentic/conversation/tools";
import { composeEngine } from "@nyaaai/agentic/engine";
import { applyEvents } from "@nyaaai/agentic/thread/apply";
import { ToolHost } from "@nyaaai/agentic/tools/host";
import { type Scripted as ScriptedRan, scriptedTool } from "@nyaaai/agentic/tools/scripted";
import type { Declared } from "@nyaaai/agentic/tools/tool";
import type { Fetch } from "@nyaaai/contract/fetch";
import { countedIds, type Ids } from "@nyaaai/contract/id";
import { parseJson } from "@nyaaai/contract/json";
import type { Json } from "@nyaaai/contract/schemaExport";
import { z } from "@nyaaai/contract/shape";
import {
	AgentMode,
	AnswerSpec,
	CompactionModel,
	ConversationOptions,
	ConversationRefusal,
	LiveFrame,
	MessageInput,
	PromptSection,
	ToolCall,
	ToolListing,
	TurnResult,
} from "@nyaaai/contract/shapes/conversation";
import { VisibleFile } from "@nyaaai/contract/shapes/history";
import { ModelUse } from "@nyaaai/contract/shapes/model";
import { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { PinnedItem, Reminder } from "@nyaaai/contract/shapes/reminder";
import { ApiFamily, Effort, HeaderList } from "@nyaaai/contract/shapes/step";
import { CallEffect, Slots, Spend, Thread } from "@nyaaai/contract/shapes/thread";
import { ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { ToolFailure } from "@nyaaai/contract/shapes/tool";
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
import { fitCases } from "../caseSources/conversationFit";
import { frontCases } from "../caseSources/conversationFront";
import { hostCases } from "../caseSources/conversationHost";
import { EMPTY } from "../caseSources/threadKit";
import { rowFor, stubbedKinds } from "./engineKit";
import { plantedAll, storedKey } from "./keyKit";

////////////////////////////////
//  Shapes

export const ConversationReply = z.object({ status: z.int(), headers: HeaderList, chunks: z.array(z.string()) });

const SCRIPTED = {
	startMs: z.int(),
	entries: z.array(ProviderEntry),
	keys: z.record(z.string(), storedKey()),
	/** Registry model keys. */
	rows: z.array(z.string()),
	/** Model token limits, by kind and row key ("opencode openai/gpt-6-luna"), else by row key. */
	promptLimits: z.record(z.string(), z.int()).exactOptional(),
	/** Each price tier's first prompt token, keyed as `promptLimits`; a keyed model is priced. */
	promptTiers: z.record(z.string(), z.array(z.int())).exactOptional(),
	/** Most tokens a reply may hold, keyed as `promptLimits`. */
	outputLimits: z.record(z.string(), z.int()).exactOptional(),
	/** Each binding's API family, keyed as `promptLimits`; unkeyed bindings speak Chat. */
	apis: z.record(z.string(), ApiFamily).exactOptional(),
	/** Network replies in order. */
	exchanges: z.array(ConversationReply),
};
const Scripted = z.object(SCRIPTED);

/** One-based crossing count. */
const ConversationWhen = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("store"), event: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("tool"), tool: z.string(), nth: z.int().min(1) }),
	/** The host's answer to a call, come back. Hooks only; the trace does not show it. */
	z.object({ kind: z.literal("answered"), tool: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("state"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("seen"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("compactor"), nth: z.int().min(1) }),
	z.object({ kind: z.literal("live"), frame: z.string(), nth: z.int().min(1) }),
	z.object({ kind: z.literal("request"), nth: z.int().min(1) }),
]);

/** Callback actions are not awaited. */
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
	z.object({ kind: z.literal("reload") }),
	/** Reopens the current record. */
	z.object({ kind: z.literal("reopen"), options: ConversationOptions }),
	z.object({ kind: z.literal("interrupt"), reason: z.enum(["person", "deadline"]) }),
	z.object({ kind: z.literal("steer"), message: MessageInput }),
	z.object({ kind: z.literal("say"), message: MessageInput }),
	/** Last steered message. */
	z.object({ kind: z.literal("withdraw") }),
	z.object({ kind: z.literal("advance"), ms: z.int().min(0) }),
	z.object({ kind: z.literal("rewind"), message: z.string(), slots: Slots.exactOptional() }),
	z.object({ kind: z.literal("redo") }),
	z.object({ kind: z.literal("compactAbove"), row: z.string() }),
	z.object({ kind: z.literal("uncompact") }),
	/** The last compaction. */
	z.object({ kind: z.literal("clearAbove") }),
	z.object({ kind: z.literal("branch"), through: z.string() }),
]);

const ConversationHook = z.object({ when: ConversationWhen, do: ConversationAction });

/** A scripted tool's answer to one call. */
const ScriptedAnswer = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("value"),
		value: z.unknown(),
		effect: CallEffect.exactOptional(),
		note: z.string().exactOptional(),
		slots: Slots.exactOptional(),
	}),
	z.object({
		kind: z.literal("failure"),
		error: ToolFailure,
		effect: CallEffect.exactOptional(),
		slots: Slots.exactOptional(),
	}),
	/** A crash. */
	z.object({ kind: z.literal("throw"), message: z.string() }),
]);
type ScriptedAnswer = z.infer<typeof ScriptedAnswer>;

/** Faults exclude frames, requests, and hung stores. */
const ConversationFault = z.object({ when: ConversationWhen, fault: z.enum(["throw", "reject", "hang"]) });

const ConversationCrossing = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("store"), event: ThreadEvent }),
	z.object({ kind: z.literal("state"), runId: z.string() }),
	z.object({ kind: z.literal("tool"), call: ToolCall }),
	z.object({ kind: z.literal("seen"), runId: z.string(), files: z.array(VisibleFile) }),
	z.object({ kind: z.literal("compactor") }),
	z.object({ kind: z.literal("live"), frame: LiveFrame }),
	/** JSON request body. */
	z.object({ kind: z.literal("request"), url: z.string(), body: z.unknown() }),
]);
type Crossing = z.infer<typeof ConversationCrossing>;

const FaultAt = z.enum(["store", "tool", "state", "seen", "compactor"]);
type FaultAt = z.infer<typeof FaultAt>;

const ConversationAnswer = z.object({
	action: z.enum([
		"send",
		"apply",
		"use",
		"reload",
		"reopen",
		"interrupt",
		"steer",
		"say",
		"withdraw",
		"advance",
		"rewind",
		"redo",
		"compactAbove",
		"uncompact",
		"clearAbove",
		"branch",
	]),
	result: TurnResult.exactOptional(),
	/** Steered or said message id. */
	message: z.string().exactOptional(),
	delivery: z.enum(["joined", "started", "already"]).exactOptional(),
	/** The run a said message went to. */
	runId: z.string().exactOptional(),
	/** A rewind's or a summary's id. */
	id: z.string().exactOptional(),
	branch: Thread.exactOptional(),
	refusal: ConversationRefusal.exactOptional(),
	/** Apply refusal. */
	recordRefusal: ThreadRefusal.exactOptional(),
	/** Refusal notice kind. */
	notice: z.string().exactOptional(),
	/** Wheel time. */
	nowMs: z.int().exactOptional(),
	threw: z.enum([...FaultAt.options, "other"]).exactOptional(),
});
type Answer = z.infer<typeof ConversationAnswer>;

////////////////////////////////
//  Constants

const UTF8 = new TextEncoder();

////////////////////////////////
//  Classes

class HostFault extends Error {
	constructor(readonly at: FaultAt) {
		super(`The host failed at ${at}.`);
	}
}

////////////////////////////////
//  Functions & Helpers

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

function scriptedOf(answer: ScriptedAnswer): ScriptedRan {
	if (answer.kind === "throw") return { throws: answer.message };
	const carried = {
		...(answer.effect === undefined ? {} : { effect: answer.effect }),
		...(answer.slots === undefined ? {} : { slots: answer.slots }),
	};
	if (answer.kind === "failure") return { ok: false, error: answer.error, ...carried };
	return {
		ok: true,
		value: answer.value as Json,
		...carried,
		...(answer.note === undefined ? {} : { note: answer.note }),
	};
}

/** Any output; read-only where the engine may run it again. */
function declared(listing: ToolListing): Declared {
	const again = listing.restores === true || listing.pinned === true;
	return { ...listing, outputSchema: {}, ...(again ? { readOnly: true as const } : {}) };
}

/** A tool host whose tools answer what `answers` holds for each, in order. */
function scriptedTools(answers: Record<string, ScriptedAnswer[]>) {
	const scripts = new Map(Object.entries(answers).map(([name, each]) => [name, each.map(scriptedOf)]));
	const scriptOf = (name: string): ScriptedRan[] => {
		const held = scripts.get(name) ?? [];
		scripts.set(name, held);
		return held;
	};
	const tools = new ToolHost<string, undefined>({
		resolve: async () => ({ ok: true, bound: { context: undefined } }),
	});
	let unmount = () => {};
	/** The host holds what `listings` names; a script outlives its mount. */
	const mount = (listings: readonly ToolListing[]): void => {
		unmount();
		const made = tools.mount({
			source: "case",
			tools: listings
				.filter((listing) => !answersItself(listing))
				.map((listing) => scriptedTool(declared(listing), scriptOf(listing.name))),
			answered: listings.filter(answersItself),
		});
		if (!made.ok)
			throw new Error(
				`The case's tools do not mount: ${made.problems.map(({ tool, code }) => `${tool} ${code}`).join(", ")}.`,
			);
		unmount = made.unmount;
	};
	const call: ConversationHost["call"] = (held, signal) => tools.answer(held.runId, held, signal);
	return { mount, call };
}

export function exchangeOf(held: z.infer<typeof ConversationReply>): ScriptedExchange {
	return {
		status: held.status,
		headers: held.headers,
		chunks: held.chunks.map((text) => ({ bytes: UTF8.encode(text) })),
	};
}

/** An engine over the scripted network, which tells `sent` of each request body. */
export function scriptedEngine(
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
		// Engine replaces this scheduler.
		kindDeps: () => ({
			fetch,
			scheduler: fakeScheduler(new TimerWheel(0)),
			log: () => {},
			userAgent: "cases/1.0",
		}),
		zdrOnly: () => true,
		ids: countedIds("gate-"),
		kinds: stubbedKinds(registry.rows, () => ({ kind: "ok" }), undefined, held),
	});
	const close = () => {
		engine.dispose();
		if (played.waited() > 0) throw new Error("two requests reached the network at once");
	};
	return { engine, close };
}

const threwOf = (error: unknown): NonNullable<Answer["threw"]> => (error instanceof HostFault ? error.at : "other");

/** A started run's end is part of the answer. */
async function saidOf(said: Said): Promise<Answer> {
	if (!said.ok) return { action: "say", refusal: said.refusal };
	const { delivery, message, runId } = said;
	return {
		action: "say",
		delivery,
		message,
		...(runId === undefined ? {} : { runId }),
		...(delivery === "started" ? { result: await said.ended } : {}),
	};
}

function sentOf(sent: Sent): Answer {
	return sent.ok ? { action: "send", result: sent.result } : { action: "send", refusal: sent.refusal };
}

/** Hook crossing key. */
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
		case "answered":
			return `answered ${when.tool}`;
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
		ConversationScripted: ScriptedAnswer,
		ConversationFault,
		ConversationCrossing,
		ConversationAnswer,
	},
	kinds: {
		/** Scripted conversation trace. */
		run: kind(
			z.object({
				...SCRIPTED,
				/** Initial thread events. */
				thread: z.object({
					id: z.string(),
					model: z.string().exactOptional(),
					effort: z.string().exactOptional(),
					events: z.array(ThreadEvent),
				}),
				options: ConversationOptions,
				idPrefix: z.string(),
				host: z.object({
					/** What each tool's handler answers, in order. */
					answers: z.record(z.string(), z.array(ScriptedAnswer)),
					/** Empty after exhaustion. */
					states: z.array(z.array(Reminder)),
					/** Omitted means no method. */
					compactor: CompactionModel.nullable().exactOptional(),
				}),
				steps: z.array(ConversationAction).min(1),
				hooks: z.array(ConversationHook),
				faults: z.array(ConversationFault).exactOptional(),
			}),
			z.object({
				trace: z.array(ConversationCrossing),
				/** Results preserve start order. */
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
					if (
						when.kind === "live" ||
						when.kind === "request" ||
						when.kind === "answered" ||
						(when.kind === "store" && fault === "hang")
					)
						throw new Error(`No ${fault} fault at ${when.kind}.`);

				const results: Array<Answer | undefined> = [];
				const pending: Array<Promise<void>> = [];
				let steered: string | undefined;
				let summary: string | undefined;
				let held: Conversation | undefined;
				const talk = (): Conversation => {
					if (held === undefined) throw new Error("No conversation yet.");
					return held;
				};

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
								talk().use(mounted(action.options));
								made = Promise.resolve({ action: "use" });
								break;
							case "reload":
								talk().reload();
								made = Promise.resolve({ action: "reload" });
								break;
							case "reopen":
								held = opened(talk().current(), action.options);
								made = Promise.resolve({ action: "reopen" });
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
							case "say":
								made = talk().say(action.message).then(saidOf);
								break;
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
										summary = out.summary;
										return { action: "compactAbove", id: out.summary };
									});
								break;
							case "uncompact":
								made = talk()
									.uncompact()
									.then((out) =>
										out.ok
											? { action: "uncompact" }
											: { action: "uncompact", refusal: out.refusal },
									);
								break;
							case "clearAbove":
								made = talk()
									.clearAbove(summary ?? "")
									.then((out) =>
										out.ok
											? { action: "clearAbove" }
											: { action: "clearAbove", refusal: out.refusal },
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

				const counts = new Map<string, number>();
				/** Counts a moment and starts its hooks. */
				const heard = (thing: string): number => {
					const nth = (counts.get(thing) ?? 0) + 1;
					counts.set(thing, nth);
					for (const hook of input.hooks)
						if (hook.when.nth === nth && thingWhen(hook.when) === thing) void begin(hook.do);
					return nth;
				};
				const cross = (crossing: Crossing) => {
					trace.push(crossing);
					const thing = thingOf(crossing);
					const nth = heard(thing);
					return faults.find(({ when }) => when.nth === nth && thingWhen(when) === thing)?.fault;
				};

				const tools = scriptedTools(input.host.answers);
				/** The host holds what the options list. */
				const mounted = (options: ConversationOptions): ConversationOptions => {
					tools.mount(options.tools);
					return options;
				};
				const states = [...input.host.states];
				const { compactor } = input.host;
				const opened = (thread: Thread, options: ConversationOptions): Conversation =>
					open({
						engine,
						scheduler,
						ids,
						thread,
						options: mounted(options),
						host: {
							store: (event) => answered("store", cross({ kind: "store", event }), async () => {}),
							state: (runId) =>
								answered("state", cross({ kind: "state", runId }), async () => states.shift() ?? []),
							call: (call, signal) =>
								answered("tool", cross({ kind: "tool", call }), () =>
									tools.call(call, signal).then((answer) => {
										heard(`answered ${call.tool}`);
										return answer;
									}),
								),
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
				held = opened(start, input.options);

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
					engine: z.literal(true).exactOptional(),
					mode: AgentMode.exactOptional(),
					pinned: z.array(PinnedItem).exactOptional(),
					text: z.string(),
					/** Its run's tools, and what each one's handler answers, in order. */
					tools: z
						.object({
							listings: z.array(ToolListing),
							answers: z.record(z.string(), z.array(ScriptedAnswer)),
						})
						.exactOptional(),
					stepCap: z.int().min(1).exactOptional(),
					runId: z.string().exactOptional(),
					slots: Slots.exactOptional(),
					answer: AnswerSpec.exactOptional(),
					deadlineMs: z.int().min(0).exactOptional(),
				}),
			}),
			z.object({
				requests: z.array(z.unknown()),
				result: TurnResult,
				thread: Thread,
				text: z.string(),
				spent: Spend.exactOptional(),
			}),
			async (input) => {
				const scheduler = fakeScheduler(new TimerWheel(input.startMs));
				const requests: unknown[] = [];
				const { engine, close } = scriptedEngine(input, scheduler, (_url, body) => requests.push(body));
				const { tools: scripted, ...question } = input.question;
				let tools: QuestionTools | undefined;
				if (scripted !== undefined) {
					const host = scriptedTools(scripted.answers);
					host.mount(scripted.listings);
					tools = { listings: scripted.listings, call: host.call };
				}
				const asked = await ask(
					{ engine, scheduler, ids: countedIds(input.idPrefix) },
					{ ...question, ...(tools === undefined ? {} : { tools }) },
				);
				close();
				return { requests, ...asked };
			},
		),
	},
	sources: casesFor("conversation", conversationCases, compactionCases, hostCases, frontCases, fitCases),
});
