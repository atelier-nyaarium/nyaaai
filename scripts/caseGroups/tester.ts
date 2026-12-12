import { modelsNotice } from "@nyaaai/agentic/modelTest/context";
import { testModel } from "@nyaaai/agentic/modelTest/modelTest";
import { testerTools } from "@nyaaai/agentic/modelTest/tools";
import { EntryRegistry } from "@nyaaai/agentic/provider/incarnation";
import { KINDS, type KindDeps, type Tester } from "@nyaaai/agentic/provider/kind";
import type { Fetch } from "@nyaaai/contract/fetch";
import { countedIds } from "@nyaaai/contract/id";
import { z } from "@nyaaai/contract/shape";
import { Notice } from "@nyaaai/contract/shapes/health";
import { ModelStatus, Price, TestRecord } from "@nyaaai/contract/shapes/model";
import { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { Check, TestView } from "@nyaaai/contract/shapes/settings";
import { Effort } from "@nyaaai/contract/shapes/step";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { fakeScheduler, TimerWheel } from "@nyaaai/testkit/scheduler";
import { scriptedFetch } from "@nyaaai/testkit/scriptedFetch";
import { scriptedEntryKeys, scriptedProviderList } from "@nyaaai/testkit/scriptedPorts";
import { testerCases } from "../caseSources/tester";
import { ConversationReply, exchangeOf } from "./conversation";

////////////////////////////////
//  Shapes

/** Stub tester view. */
const TesterView = z.object({
	status: ModelStatus,
	/** Analysis-specific status. */
	analysis: ModelStatus.exactOptional(),
	efforts: z.array(Effort),
	hosts: z.array(z.string()),
	price: z.union([Price, z.literal("free"), z.literal("unknown")]).exactOptional(),
});

const TestState = TestView.pick({ checks: true, current: true, spent: true, estimated: true });

const TesterResult = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("completed"), record: TestRecord }),
	z.object({ kind: z.literal("cancelled") }),
	z.object({ kind: z.literal("unavailable"), status: ModelStatus }),
	/** Run error message. */
	z.object({ kind: z.literal("error"), message: z.string() }),
]);

////////////////////////////////
//  Functions & Helpers

const KEY = "fake-tester-key";

////////////////////////////////
//  Group

export const tester = caseGroup("tester", {
	shapes: { TesterView, TesterState: TestState, TesterResult },
	kinds: {
		/** Whether the tester scores each notice against the model. */
		notices: kind(
			z.object({ notices: z.array(Notice) }),
			z.object({ models: z.array(z.boolean()) }),
			async ({ notices }) => ({
				models: notices.map(modelsNotice),
			}),
		),
		/** Scripted tester run. */
		run: kind(
			z.object({
				startMs: z.int(),
				entry: ProviderEntry,
				/** Tested row ID. */
				id: z.string(),
				listed: z.object({ label: z.string(), reasoning: z.boolean() }).nullable(),
				view: TesterView,
				/** Ordered network replies. */
				exchanges: z.array(ConversationReply),
				only: z.array(Check).exactOptional(),
				runs: z.int().min(1).exactOptional(),
				/** One-based cancellation request. */
				cancelAt: z.int().min(1).exactOptional(),
			}),
			z.object({
				result: TesterResult,
				states: z.array(TestState),
				log: z.array(z.string()),
				/** Network request count. */
				requests: z.int(),
			}),
			async (input) => {
				const scheduler = fakeScheduler(new TimerWheel(input.startMs));
				const played = scriptedFetch(input.exchanges.map(exchangeOf), scheduler);
				const abort = new AbortController();
				let requests = 0;
				const fetch: Fetch = (request, signal) => {
					requests += 1;
					if (requests === input.cancelAt) abort.abort();
					return played.fetch(request, signal);
				};
				const deps: KindDeps = { fetch, scheduler, log: () => {}, userAgent: "cases/1.0" };
				const entries = new EntryRegistry({
					list: scriptedProviderList([input.entry]),
					keys: scriptedEntryKeys(),
				});
				const incarnation = entries.incarnation(input.entry.id);
				if (incarnation === undefined) throw new Error("The entry is listed.");
				const named = KINDS[input.entry.kind];
				if (named === undefined) throw new Error("The entry's kind is known.");
				const transport = named.transport(input.entry, { get: async () => KEY }, deps);
				const { view } = input;
				const stub: Tester = {
					listed: async () => input.listed ?? undefined,
					view: async (row, use) => ({
						row,
						status: use.name === "analysis" ? (view.analysis ?? view.status) : view.status,
						efforts: view.efforts,
						hosts: view.hosts,
						...(view.price === undefined ? {} : { price: view.price }),
					}),
				};
				const states: z.input<typeof TestState>[] = [];
				const log: string[] = [];
				const ids = countedIds("t-");
				let result: z.input<typeof TesterResult>;
				try {
					result = await testModel(
						input.id,
						{
							signal: abort.signal,
							progress: (state) => states.push(state),
							...(input.only === undefined ? {} : { only: input.only }),
							...(input.runs === undefined ? {} : { runs: input.runs }),
						},
						{
							incarnation,
							kind: named,
							deps,
							transport,
							tester: stub,
							tools: testerTools(),
							now: scheduler.nowMs,
							newId: ids.newId,
							log: (line) => log.push(line),
							scheduler,
						},
					);
				} catch (error) {
					result = { kind: "error", message: error instanceof Error ? error.message : "thrown" };
				}
				entries.dispose();
				return { result, states, log, requests };
			},
		),
	},
	sources: casesFor("tester", testerCases),
});
