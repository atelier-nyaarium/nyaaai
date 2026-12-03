import {
	CHAT,
	composeEngine,
	KINDS,
	meteredOf,
	type ProviderKind,
	parseRowKey,
	replyText,
} from "@nyaaai/agentic/engine";
import type { EntryCatalog } from "@nyaaai/agentic/provider/kind";
import type { Fetch } from "@nyaaai/contract/fetch";
import { headerOf } from "@nyaaai/contract/headers";
import { countedIds } from "@nyaaai/contract/id";
import { compareText } from "@nyaaai/contract/order";
import { z } from "@nyaaai/contract/shape";
import type { ModelRow } from "@nyaaai/contract/shapes/model";
import { KeyState, ProviderEntry, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import type { CanonicalRequest } from "@nyaaai/contract/shapes/step";
import { GenerationStats, UnfilledRecord } from "@nyaaai/contract/shapes/usage";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { fakeScheduler, TimerWheel } from "@nyaaai/testkit/scheduler";
import {
	type HeldAnswer,
	scriptedEntryKeys,
	scriptedModelRegistry,
	scriptedProviderList,
	scriptedUsageSink,
} from "@nyaaai/testkit/scriptedPorts";
import { engineCases } from "../caseSources/engine";
import { BudgetChanges, changesOf } from "./budgetKit";
import { rowOfKey } from "./catalogKit";
import { planted, plantedAll, storedKey } from "./keyKit";
import { localRowOf } from "./localKit";

////////////////////////////////
//  Shapes

/** A listener of the changed signal, and what it does when told. */
const EngineListener = z.object({ name: z.string(), does: z.enum(["nothing", "throw", "dispose"]) });

const EngineStep = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("start") }),
	/** A whole reply through the engine's resolver and lifecycle. */
	z.object({ kind: z.literal("send"), model: z.string() }),
	z.object({ kind: z.literal("check"), entry: z.string() }),
	/** What every key check of a kind answers from here. */
	z.object({ kind: z.literal("answers"), of: ProviderKindName, state: KeyState }),
	/** An entry's catalog lists its server again. */
	z.object({ kind: z.literal("discover"), entry: z.string() }),
	/** A port changes, and tells. */
	z.object({ kind: z.literal("list"), entries: z.array(ProviderEntry) }),
	z.object({ kind: z.literal("key"), id: z.string(), answer: storedKey() }),
	z.object({ kind: z.literal("registry"), rows: z.array(z.string()) }),
	/** A bill: a health change that names no key. */
	z.object({ kind: z.literal("billed"), entry: z.string(), source: z.string() }),
	z.object({ kind: z.literal("advance"), ms: z.int().min(0) }),
	/** The next discovery request, or `unfilled` answer, waits for `release`; the next step reaches it. */
	z.object({ kind: z.literal("hold"), at: z.enum(["request", "unfilled"]) }),
	z.object({ kind: z.literal("release") }),
	/** A listener unsubscribes. */
	z.object({ kind: z.literal("leave"), name: z.string() }),
	z.object({ kind: z.literal("dispose") }),
]);

const EngineRequest = z.object({
	/** Its method and URL. */
	request: z.string(),
	authorization: z.string().nullable(),
	/** What its span had left. */
	totalMs: z.int(),
});

const EngineStepOut = z.object({
	/** The wheel's time when the step ended. */
	nowMs: z.int(),
	/** Listeners told during the step, each once, in the order first told. */
	told: z.array(z.string()),
	/** What a `send` came to; no entry when none served it. */
	sent: z.object({ entry: z.string().nullable(), text: z.string() }).nullable(),
	/** The distinct requests of the step, in text order. */
	requests: z.array(EngineRequest),
	/** Every listed entry's key state. */
	keys: z.array(z.object({ entry: z.string(), state: KeyState })),
	/** Records that wait for a stats read. */
	queued: z.array(z.string()),
	/** Stats written during the step. */
	fills: z.array(z.object({ id: z.string(), stats: GenerationStats })),
	/** Asks of `unfilled` so far. */
	restores: z.int(),
	/** Timers that wait. */
	timers: z.int(),
});

////////////////////////////////
//  Constants

const REQUEST: CanonicalRequest = {
	model: "m",
	system: [],
	history: [],
	cache: { kind: "none" },
	session: "session-1",
	zdrOnly: true,
};

const UTF8 = new TextEncoder();

////////////////////////////////
//  Functions & Helpers

function rowFor(key: string): ModelRow {
	return parseRowKey(key)?.kind === "local" ? localRowOf(key) : rowOfKey(key);
}

/** Every bound row, served as it is; only servers named by URL are listed over the network. */
const hostedCatalog = (name: ProviderKindName, rows: () => readonly ModelRow[]): EntryCatalog => ({
	views: async () =>
		rows()
			.filter((row) => row.bindings[name] !== undefined)
			.map((row) => ({ row, status: "ok" as const, efforts: [], hosts: [] })),
	idle: async () => {},
});

/** Merged reads may ask once or more. */
function distinct(seen: ReadonlyArray<z.infer<typeof EngineRequest>>): Array<z.infer<typeof EngineRequest>> {
	const held = new Map(seen.map((each) => [JSON.stringify(each), each]));
	return [...held.values()].sort((left, right) => compareText(left.request, right.request));
}

////////////////////////////////
//  Group

export const engine = caseGroup("engine", {
	shapes: { EngineListener, EngineStep, EngineRequest, EngineStepOut },
	kinds: {
		/** An engine over scripted ports and the wheel; key checks answer what the script says. */
		run: kind(
			z.object({
				startMs: z.int(),
				entries: z.array(ProviderEntry),
				/** The store's answers by entry id; an entry with none answers none. */
				keys: z.record(z.string(), storedKey()),
				/** The registry's rows, by key. */
				rows: z.array(z.string()),
				/** JSON replies by method and URL; any other request gets 404. */
				replies: z.record(z.string(), z.unknown()),
				budgets: BudgetChanges.exactOptional(),
				/** Usage sink ids in order; none after they run out. */
				usageIds: z.array(z.string()),
				/** What `unfilled` lists. */
				unfilled: z.array(UnfilledRecord),
				/** Subscribed in order, once the engine is built. */
				listeners: z.array(EngineListener),
				steps: z.array(EngineStep).min(1),
			}),
			z.object({
				/** What building did. */
				built: z.object({ keyReads: z.int(), usageCalls: z.int(), requests: z.int(), timers: z.int() }),
				steps: z.array(EngineStepOut),
			}),
			async (input) => {
				const wheel = new TimerWheel(input.startMs);
				const list = scriptedProviderList(input.entries);
				const keys = scriptedEntryKeys(plantedAll(input.keys, input.entries));
				const registry = scriptedModelRegistry(input.rows.map(rowFor));
				const usage = scriptedUsageSink();
				usage.setIds(input.usageIds);
				usage.setUnfilled(input.unfilled);

				let hold: HeldAnswer | undefined;
				let nextRequest: { reached: () => void; released: Promise<void> } | undefined;
				const holdRequest = (): HeldAnswer => {
					let reached = () => {};
					let release = () => {};
					const asked = new Promise<void>((resolve) => {
						reached = resolve;
					});
					const released = new Promise<void>((resolve) => {
						release = resolve;
					});
					nextRequest = { reached, released };
					return { asked, release };
				};

				/** Every sign of work that may lead to more. */
				let activity = 0;
				let open = 0;
				let crowded = false;
				let seen: Array<z.infer<typeof EngineRequest>> = [];
				const fetch: Fetch = async (request) => {
					activity += 1;
					crowded ||= open > 0;
					open += 1;
					const line = `${request.method} ${request.url}`;
					seen.push({
						request: line,
						authorization: headerOf(request.headers, "authorization") ?? null,
						totalMs: request.budget.totalMs,
					});
					const held = nextRequest;
					nextRequest = undefined;
					if (held !== undefined) {
						held.reached();
						await held.released;
					}
					open -= 1;
					const found = Object.hasOwn(input.replies, line);
					const body = JSON.stringify(found ? input.replies[line] : {});
					return {
						status: found ? 200 : 404,
						headers: [["content-type", "application/json"]],
						chunks: (async function* () {
							yield UTF8.encode(body);
						})(),
					};
				};

				const states = new Map<ProviderKindName, KeyState>();
				const catalogs: EntryCatalog[] = [];
				const kinds = Object.fromEntries(
					Object.values(KINDS).map((real): [string, ProviderKind] => [
						real.kind,
						{
							...real,
							check: async () => states.get(real.kind) ?? { kind: "ok" },
							catalog: (...given) => {
								const made =
									real.field === "url"
										? real.catalog(...given)
										: hostedCatalog(real.kind, registry.rows);
								catalogs.push(made);
								return made;
							},
						},
					]),
				) as typeof KINDS;

				const engine = composeEngine({
					list,
					keys,
					registry,
					usage,
					scheduler: fakeScheduler(wheel),
					// The engine's scheduler replaces this one.
					kindDeps: () => ({
						fetch,
						scheduler: fakeScheduler(new TimerWheel(0)),
						log: () => {},
						userAgent: "cases/1.0",
					}),
					zdrOnly: () => true,
					ids: countedIds("gate-"),
					kinds,
					...(input.budgets === undefined ? {} : { budgets: changesOf(input.budgets) }),
				});
				const calls = usage.calls();
				const built = {
					keyReads: keys.reads(),
					usageCalls: calls.record + calls.fill + calls.filled + calls.unfilled,
					requests: seen.length,
					timers: wheel.waiting().length,
				};

				engine.health.onChange(() => {
					activity += 1;
				});
				let told: string[] = [];
				const leave = new Map<string, () => void>();
				for (const { name, does } of input.listeners) {
					leave.set(
						name,
						engine.onRoutesChanged(() => {
							if (!told.includes(name)) told.push(name);
							if (does === "throw") throw new Error("The listener failed.");
							if (does === "dispose") engine.dispose();
						}),
					);
				}

				/** Runs until nothing is left to run but what is held. */
				const settle = async () => {
					await hold?.asked;
					for (;;) {
						const before = activity;
						await engine.health.idle();
						await engine.stats.idle();
						if (hold === undefined) {
							await engine.idle();
							for (const catalog of catalogs) await catalog.idle();
						}
						if (activity === before) return;
					}
				};

				const send = async (model: string) => {
					const routes = await engine.resolver.routes(model, CHAT);
					if (!routes.ok) return { entry: null, text: "" };
					const { signal } = new AbortController();
					const attempt = await engine.lifecycle.run(
						routes.candidates,
						{
							tag: { feature: "chat" },
							signal,
							send: (route) =>
								route.transport.complete(
									route.codec,
									{ ...REQUEST, model: route.binding.id, zdrOnly: route.zdrOnly },
									signal,
								),
							read: meteredOf,
						},
						{},
					);
					return attempt.ok
						? { entry: attempt.route.entry.id, text: replyText(attempt.value) }
						: { entry: null, text: "" };
				};

				const entryOf = (id: string) => {
					const entry = list.entries().find((each) => each.id === id);
					if (entry === undefined) throw new Error(`No entry ${id}.`);
					return entry;
				};

				const steps: Array<z.infer<typeof EngineStepOut>> = [];
				for (const step of input.steps) {
					told = [];
					seen = [];
					const filled = usage.fills().length;
					let sent: z.infer<typeof EngineStepOut>["sent"] = null;
					if (step.kind === "hold") {
						hold = step.at === "request" ? holdRequest() : usage.holdUnfilled();
					} else {
						switch (step.kind) {
							case "start":
								engine.start();
								break;
							case "send":
								sent = await send(step.model);
								break;
							case "check":
								engine.health.check(step.entry);
								break;
							case "answers":
								states.set(step.of, step.state);
								break;
							case "discover":
								engine.resolver.route(entryOf(step.entry)).catalog.rediscover?.();
								break;
							case "list":
								list.set(step.entries);
								break;
							case "key":
								keys.set(
									step.id,
									planted(
										step.answer,
										list.entries().find((each) => each.id === step.id),
									),
								);
								break;
							case "registry":
								registry.setRows(step.rows.map(rowFor));
								break;
							case "billed":
								engine.health.billed(step.entry, { source: step.source });
								break;
							case "advance":
								wheel.advance(step.ms);
								break;
							case "release":
								hold?.release();
								hold = undefined;
								break;
							case "leave":
								leave.get(step.name)?.();
								break;
							case "dispose":
								engine.dispose();
								break;
						}
						await settle();
					}
					if (crowded) throw new Error(`step ${steps.length + 1} gave two calls the network at once`);
					steps.push({
						nowMs: wheel.nowMs(),
						told,
						sent,
						requests: distinct(seen),
						keys: list.entries().map(({ id }) => ({ entry: id, state: engine.health.status(id) })),
						queued: engine.stats.queued().map((each) => each.id),
						fills: usage.fills().slice(filled),
						restores: usage.unfilledAsks().length,
						timers: wheel.waiting().length,
					});
				}
				engine.dispose();
				return { built, steps };
			},
		),
	},
	sources: casesFor("engine", engineCases),
});
