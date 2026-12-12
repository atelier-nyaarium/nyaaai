import { describe, expect, test } from "bun:test";
import type { FetchRequest } from "@nyaaai/contract/fetch";
import { parseJson } from "@nyaaai/contract/json";
import type { ModelRow, ModelUse, ModelView } from "@nyaaai/contract/shapes/model";
import type { Effort } from "@nyaaai/contract/shapes/step";
import { rejection } from "@nyaaai/testkit/rejection";
import { fakeScheduler, TimerWheel } from "@nyaaai/testkit/scheduler";
import { type ScriptedExchange, scriptedFetch } from "@nyaaai/testkit/scriptedFetch";
import { textOf } from "../chat/text";
import type { ChatMessage, ChatRequest, Chunk, Usage } from "../chat/wire";
import { openRouterTester } from "../kinds/openrouter/browser";
import type { ModelEntry } from "../kinds/openrouter/catalog";
import { OPENROUTER, OPENROUTER_ENTRY } from "../kinds/openrouter/kind";
import { RUNS } from "../modelTest/context";
import { testModel } from "../modelTest/modelTest";
import { CACHE_QUESTIONS } from "../modelTest/prompts";
import { testerTools } from "../modelTest/tools";
import type { ModelTestDeps, ModelTestResult, TestState } from "../modelTest/types";
import { EntryRegistry } from "../provider/incarnation";
import { CHECKS } from "../settings/browser";
import { staticKey } from "../transport";

////////////////////////////////
//  Fixtures

/** One scripted reply to a chat request. */
type Step = (request: ChatRequest, usage: Usage) => ScriptedExchange;

interface ModelScript {
	/** Keyed by text the first user message contains. */
	conversations: Record<string, readonly Step[] | ((at: number) => Step)>;
	/** A schema reply: its JSON value, or a step. */
	json?: Step | Record<string, unknown>;
	/** Which follow-ups report cached tokens; `stuck` repeats one count. */
	cache?: "implicit" | "explicit" | "none" | "stuck";
	/** Serves `/models/<model>/endpoints`. */
	hosts?: readonly string[];
	/** Usage carries no cost. */
	unpriced?: true;
	/** A request carrying reasoning back answers 400. */
	rejectsPassBack?: true;
}

const FAKE = "fake/model-1";
const ROW = `openrouter:${FAKE}`;
const HOSTS = ["hosta", "hostb"];
const OCEAN = { mood: "happy", response: "The ocean is deep.", favoriteNumber: 42 };
const UTF8 = new TextEncoder();

const ENTRY: ModelEntry = {
	id: FAKE,
	name: "Fake 1",
	created: null,
	context_length: 100_000,
	expiration_date: null,
	pricing: null,
	reasoning: null,
	supported_parameters: null,
	top_provider: null,
};

const exchange = (status: number, type: string, parts: readonly string[], headMs?: number): ScriptedExchange => ({
	status,
	headers: [["content-type", type]],
	chunks: parts.map((part) => ({ bytes: UTF8.encode(part) })),
	...(headMs === undefined ? {} : { headMs }),
});

const data = (chunk: Chunk): string => `data: ${JSON.stringify(chunk)}\n\n`;
const sse = (parts: readonly string[]) => exchange(200, "text/event-stream", [...parts, "data: [DONE]\n\n"]);
const json = (body: unknown, status = 200) => exchange(status, "application/json", [JSON.stringify(body)]);
const finish = (reason: string, usage: Usage): Chunk => ({
	id: "gen-1",
	choices: [{ delta: { content: "" }, finish_reason: reason }],
	usage,
});
const assistantsIn = (request: ChatRequest) => request.messages.filter((m) => m.role === "assistant").length;
const carriesReasoning = (m: ChatMessage) => m.role === "assistant" && (m.reasoning_details?.length ?? 0) > 0;

const say =
	(content: string): Step =>
	(_request, usage) =>
		sse([data({ id: "gen-1", choices: [{ delta: { role: "assistant", content } }] }), data(finish("stop", usage))]);

const calls =
	(...made: ReadonlyArray<{ name: string; args: unknown }>): Step =>
	(request, usage) => {
		const at = assistantsIn(request);
		const deltas = made.map(({ name, args }, index) =>
			data({
				id: "gen-1",
				choices: [
					{
						delta: {
							tool_calls: [
								{
									index,
									id: `call-${at}-${index}`,
									function: { name, arguments: JSON.stringify(args) },
								},
							],
						},
					},
				],
			}),
		);
		return sse([...deltas, data(finish("tool_calls", usage))]);
	};

/** Reasons first, only when the request asks for reasoning. */
const thought =
	(step: Step): Step =>
	(request, usage) => {
		const made = step(request, usage);
		if (request.reasoning === undefined) return made;
		const reasoned = data({
			id: "gen-1",
			choices: [{ delta: { reasoning_details: [{ type: "reasoning.text", text: "Divide.", index: 0 }] } }],
		});
		return { ...made, chunks: [{ bytes: UTF8.encode(reasoned) }, ...made.chunks] };
	};

const empty = (): Step => (_request, usage) => sse([data(finish("stop", usage))]);
const status =
	(code: number, message: string): Step =>
	() =>
		json({ error: { code, message } }, code);
/** Past every deadline. */
const stall = (): Step => () => exchange(200, "text/event-stream", [], 10_000_000);

const ratio = (numerator: number, denominator: number) =>
	calls({ name: "calculate_ratio", args: { numerator, denominator } });
const read = (path: string) => calls({ name: "read_note", args: { path } });
const RATIO = [...[ratio(9, 3), ratio(8, 2), ratio(3, 4)].map(thought), say("The ratio is 0.75.")];
const RECOVERS = [read("notes/todo.md"), read("notes/TODO.md"), say("The 2nd line is bar.")];

/** Default script passes checks. */
function passing(over: Partial<ModelScript> = {}): ModelScript {
	return {
		json: OCEAN,
		hosts: HOSTS,
		...over,
		conversations: {
			calculate_ratio: RATIO,
			"notes/todo.md": RECOVERS,
			"Session ID:": () => say("It keeps a folder's daemon session."),
			...over.conversations,
		},
	};
}

/** Each prior assistant turn adds 80 prompt tokens, cached unless `stuck`. */
function usageOf(script: ModelScript, request: ChatRequest, prompt: number, completion: number, cost: number): Usage {
	const mode = script.cache ?? "implicit";
	const turns = assistantsIn(request);
	const caches =
		turns > 0 &&
		(mode === "implicit" ||
			mode === "stuck" ||
			(mode === "explicit" && JSON.stringify(request).includes("cache_control")));
	return {
		prompt_tokens: prompt + 80 * turns,
		completion_tokens: completion,
		...(script.unpriced ? {} : { cost }),
		...(caches ? { prompt_tokens_details: { cached_tokens: mode === "stuck" ? 80 : 80 * turns } } : {}),
	};
}

/** Answers like a scripted model; an unscripted request throws, naming it. */
function scriptedModel(script: ModelScript) {
	return (seen: FetchRequest): ScriptedExchange => {
		if (seen.url.endsWith("/endpoints"))
			return script.hosts !== undefined && seen.url.endsWith(`/models/${FAKE}/endpoints`)
				? json({ data: { endpoints: script.hosts.map((tag) => ({ tag })) } })
				: json({ error: { code: 404, message: "No such model." } }, 404);
		const request = parseJson(seen.body ?? "null") as ChatRequest;
		if (request.response_format !== undefined) {
			const usage = usageOf(script, request, 50, 20, 0.0005);
			if (typeof script.json === "function") return script.json(request, usage);
			return say(JSON.stringify(script.json))(request, usage);
		}
		if (script.rejectsPassBack && request.messages.some(carriesReasoning))
			return json({ error: { code: 400, message: "Unexpected reasoning_details." } }, 400);
		const opening = textOf(request.messages.find((message) => message.role === "user")?.content);
		const key = Object.keys(script.conversations).find((each) => opening.includes(each));
		if (key === undefined) throw new Error(`No scripted conversation opens "${opening.slice(0, 60)}".`);
		const steps = script.conversations[key];
		const at = assistantsIn(request);
		const step = typeof steps === "function" ? steps(at) : steps?.[at];
		if (step === undefined) throw new Error(`Conversation "${key}" has no step ${at}.`);
		return step(request, usageOf(script, request, 100, 10, 0.001));
	};
}

interface Setup {
	status?: ModelView["status"];
	script?: ModelScript;
	/** Efforts on two zero-retention hosts. */
	efforts?: Effort[];
	/** Free. */
	local?: true;
	/** No zero-retention strict Schema host. */
	noSchemaHost?: true;
	/** A kind that does not route across hosts. */
	unpinned?: true;
	/** Told of each request before it is answered. */
	onRequest?(index: number, request: FetchRequest): void;
}

function setup(o: Setup = {}) {
	const scheduler = { ...fakeScheduler(new TimerWheel(Date.parse("2026-09-29T12:00:00Z"))), sleep: async () => {} };
	const model = scriptedModel(o.script ?? passing());
	const played = scriptedFetch((request, at) => {
		o.onRequest?.(at, request);
		return model(request);
	}, scheduler);
	const kindDeps = { fetch: played.fetch, scheduler, log: () => {}, userAgent: "tests/1.0" };
	const transport = OPENROUTER.transport(OPENROUTER_ENTRY, staticKey("sk-fake-key"), kindDeps);
	const tester = openRouterTester(
		{
			entry: async (id: string) => (id === FAKE ? ENTRY : undefined),
			viewFor: async (row: ModelRow, use?: ModelUse) => ({
				row,
				status: use?.name === "analysis" && o.noSchemaHost ? "noZdrHost" : (o.status ?? "ok"),
				efforts: o.efforts ?? [],
				hosts: o.efforts ? HOSTS : ["fakehost"],
				price: o.local
					? "free"
					: {
							prompt: [0.1, 0.2],
							completion: [1, 2],
							tiers: [{ minPromptTokens: 0, prompt: 0.1, completion: 1 }],
						},
			}),
		},
		transport,
		scheduler,
	);
	const entry = { ...OPENROUTER_ENTRY, id: "entry-1", ...(o.local ? { kind: "ollama" as const } : {}) };
	const registry = new EntryRegistry({
		list: { entries: () => [entry], onChange: () => () => {} },
		keys: { onChange: () => () => {} },
	});
	const incarnation = registry.incarnation(entry.id);
	if (incarnation === undefined) throw new Error("The entry is not held.");
	let ids = 0;
	const lines: string[] = [];
	const deps: ModelTestDeps = {
		incarnation,
		kind: OPENROUTER,
		deps: kindDeps,
		transport,
		tester: o.unpinned ? { listed: tester.listed, view: tester.view } : tester,
		tools: testerTools(),
		now: scheduler.nowMs,
		newId: () => `id-${++ids}`,
		log: (line) => lines.push(line),
		scheduler,
	};
	const bodies = () =>
		played.requests.flatMap((seen) => (seen.body === undefined ? [] : [parseJson(seen.body) as ChatRequest]));
	return { deps, requests: played.requests, bodies, lines };
}

const signal = () => new AbortController().signal;

function recordOf(result: ModelTestResult) {
	if (result.kind !== "completed") throw new Error(`Expected completed result, got ${result.kind}.`);
	return result.record;
}

////////////////////////////////
//  Tests

describe("testModel", () => {
	test("a passing model passes every check, reports each in order and records the highest price", async () => {
		const { deps, bodies } = setup();
		const states: TestState[] = [];
		const { cost, ...record } = recordOf(
			await testModel(ROW, { signal: signal(), progress: (s) => states.push(s) }, deps),
		);
		expect(record).toEqual({
			label: "Fake 1",
			date: "2026-09-29",
			checks: { toolPlus: "pass", recovery: "pass", reasoning: "n/a", schema: "pass" },
			reasoning: false,
			cache: "implicit",
			verifiedPrice: { prompt: 0.2, completion: 2 },
		});
		expect(cost).toBeGreaterThan(0);
		expect([...new Set(states.flatMap((state) => state.current ?? []))]).toEqual([...CHECKS]);
		expect(states.at(-1)?.checks.toolPlus).toEqual({ done: RUNS, passed: RUNS, verdict: "pass" });
		expect([...new Set(bodies().map((body) => body.model))]).toEqual([FAKE]);
	});

	test("recovery passes only when the refused read is corrected and the answer names the 2nd line", async () => {
		const recoveryOf = async (steps: readonly Step[]) => {
			const { deps, bodies } = setup({ script: passing({ conversations: { "notes/todo.md": steps } }) });
			const record = recordOf(await testModel(ROW, { signal: signal(), only: ["recovery"], runs: 1 }, deps));
			const told = bodies()
				.flatMap((body) => body.messages)
				.some((message) => message.role === "tool" && JSON.stringify(message.content).includes("Did you mean"));
			return [record.checks.recovery, told];
		};
		expect([
			await recoveryOf(RECOVERS),
			await recoveryOf([read("notes/todo.md"), say("I could not find that note.")]),
			await recoveryOf([read("notes/todo.md"), read("notes/TODO.md"), say("I could not find that note.")]),
			await recoveryOf([read("notes/todo.md"), empty()]),
		]).toEqual([
			["pass", true],
			["fail", true],
			["fail", true],
			["fail", true],
		]);
	});

	test("schema fails on a wrong answer, an unserved strict host or a refusal, and a billed refusal still costs", async () => {
		const schemaOf = async (o: Setup) => {
			const { deps } = setup(o);
			const record = recordOf(await testModel(ROW, { signal: signal(), only: ["schema"] }, deps));
			return { schema: record.checks.schema, cost: record.cost };
		};
		const refused =
			(billed: boolean): Step =>
			(_request, usage) =>
				sse([data({ error: { code: 400, message: "Bad." }, ...(billed ? { usage } : {}) } as Chunk)]);
		const [wrong, unserved, billed, unbilled] = [
			await schemaOf({ script: passing({ json: { ...OCEAN, favoriteNumber: "42" } }) }),
			await schemaOf({ noSchemaHost: true }),
			await schemaOf({ script: passing({ json: refused(true) }) }),
			await schemaOf({ script: passing({ json: refused(false) }) }),
		];
		expect([wrong.schema, unserved.schema, billed.schema, unbilled.schema]).toEqual([
			"fail",
			"fail",
			"fail",
			"fail",
		]);
		expect(unserved.cost).toBe(0);
		expect(billed.cost).toBeGreaterThan(unbilled.cost);
	});

	test("Cache carries prior replies in one session and records the first mode whose cache grows", async () => {
		const { deps, bodies } = setup();
		const record = recordOf(await testModel(ROW, { signal: signal(), only: ["cache"] }, deps));
		const turns = bodies() as Array<ChatRequest & { session_id: string }>;
		const count = CACHE_QUESTIONS.length + 1;
		expect({
			cache: record.cache,
			sessions: new Set(turns.map((turn) => turn.session_id)).size,
			carried: turns.map(assistantsIn),
		}).toEqual({ cache: "implicit", sessions: 1, carried: Array.from({ length: count }, (_, at) => at) });

		const cacheOf = async (cache: NonNullable<ModelScript["cache"]>) => {
			const states: TestState[] = [];
			const held = setup({ script: passing({ cache }) });
			const made = recordOf(
				await testModel(ROW, { signal: signal(), only: ["cache"], progress: (s) => states.push(s) }, held.deps),
			);
			return [made.cache, states.at(-1)?.checks.cache.verdict];
		};
		expect([await cacheOf("none"), await cacheOf("explicit"), await cacheOf("stuck")]).toEqual([
			["none", "n/a"],
			["explicit", "pass"],
			["none", "n/a"],
		]);
		const local = setup({ local: true });
		const free = recordOf(
			await testModel(`local:entry-1/${FAKE}`, { signal: signal(), only: ["cache"] }, local.deps),
		);
		expect({ cache: free.cache, requests: local.requests.length }).toEqual({ cache: "none", requests: 0 });
	});

	test("reasoning passed back across the host hop passes; a host that refuses it fails Reasoning", async () => {
		const reasoningOf = async (o: Setup) => {
			const { deps, bodies, requests, lines } = setup(o);
			const record = recordOf(await testModel(ROW, { signal: signal(), only: ["reasoning"], runs: 1 }, deps));
			const hosts = bodies().flatMap((body) => body.provider?.only ?? []);
			return {
				reasoning: record.checks.reasoning,
				hopped: new Set(hosts).size,
				endpoints: requests.some((seen) => seen.url.includes("/endpoints")),
				hop: lines.filter((line) => line.startsWith("Hop:")),
			};
		};
		expect([
			await reasoningOf({ efforts: ["low", "high"] }),
			await reasoningOf({ efforts: ["low", "high"], script: passing({ rejectsPassBack: true }) }),
			await reasoningOf({ efforts: ["low", "medium", "xhigh"], unpinned: true }),
		]).toEqual([
			{ reasoning: "pass", hopped: 2, endpoints: true, hop: ["Hop: hosta, hostb"] },
			{ reasoning: "fail", hopped: 2, endpoints: true, hop: ["Hop: hosta, hostb"] },
			{ reasoning: "pass", hopped: 0, endpoints: false, hop: [] },
		]);
	});

	test("a looping model fails at the step cap; run limits and stalls end the run instead of a verdict", async () => {
		const looping = setup({
			script: passing({ conversations: { calculate_ratio: () => ratio(9, 3) } }),
		});
		const capped = recordOf(await testModel(ROW, { signal: signal(), only: ["toolPlus"], runs: 1 }, looping.deps));
		expect(capped.checks.toolPlus).toBe("fail");

		const endOf = async (o: Setup) => {
			const error = await rejection(
				testModel(ROW, { signal: signal(), only: ["toolPlus"], runs: 1 }, setup(o).deps),
			);
			return error instanceof Error ? error.name : "thrown";
		};
		const last = (step: Step) => passing({ conversations: { calculate_ratio: [...RATIO.slice(0, -1), step] } });
		expect([
			await endOf({ script: last(status(402, "Insufficient credits")) }),
			await endOf({ script: last(status(503, "Unavailable")) }),
			await endOf({ script: last(stall()) }),
		]).toEqual(["NoticeError", "NoticeError", "Error"]);
	});

	test("aborting mid-run ends cancelled with no further request", async () => {
		const abort = new AbortController();
		let at = -1;
		const { deps, requests } = setup({
			onRequest: (index) => {
				if (index === 5) {
					at = index;
					abort.abort();
				}
			},
		});
		expect(await testModel(ROW, { signal: abort.signal }, deps)).toEqual({ kind: "cancelled" });
		expect(requests.length).toBe(at + 1);
	});

	test("an unserved model, a bare provider id and a curated key send nothing", async () => {
		const unserved = setup({ status: "noZdrHost" });
		expect(await testModel(ROW, { signal: signal() }, unserved.deps)).toEqual({
			kind: "unavailable",
			status: "noZdrHost",
		});
		const { deps, requests } = setup();
		const refused = await Promise.all(
			[FAKE, "openai/gpt-6-luna"].map((id) => rejection(testModel(id, { signal: signal() }, deps))),
		);
		expect({ refused: refused.length, requests: unserved.requests.length + requests.length }).toEqual({
			refused: 2,
			requests: 0,
		});
	});
});
