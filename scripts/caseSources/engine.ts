// Composition root cases. Every value is made up.

import type { CaseSource } from "../caseAdapter";
import { caseOf } from "./catalogKit";
import { A, BOX, GO, KEY, LOCAL_ROW, LUNA, NEW_KEY, OPUS, START } from "./lifecycleKit";

////////////////////////////////
//  Interfaces & Types

type Json = Record<string, unknown>;

////////////////////////////////
//  Constants

const MINUTE = 60_000;

const SCREEN = { name: "screen", does: "nothing" };

/** Its discovery is one request. */
const SERVER = { id: "server", kind: "compatible", label: "Server", url: "http://server.local:8000/v1" };

const REPLIES = {
	"POST https://openrouter.ai/api/v1/chat/completions": answer("gen-router", "From the router."),
	"POST https://opencode.ai/inference/go/openai/v1/chat/completions": answer("gen-go", "From the plan."),
	"POST http://box.local:11434/v1/chat/completions": answer("gen-box", "From the box."),
	"GET https://openrouter.ai/api/v1/generation?id=gen-router": { data: { provider_name: "Acme", latency: 800 } },
	"GET https://openrouter.ai/api/v1/generation?id=gen-old": { data: { provider_name: "Acme", latency: 900 } },
	"GET http://server.local:8000/v1/models": { data: [{ id: "qwen" }] },
	"GET http://box.local:11434/api/tags": { models: [{ name: "qwen" }] },
	"POST http://box.local:11434/api/show": {
		capabilities: ["completion", "tools"],
		parameters: "num_ctx 32768",
	},
};

////////////////////////////////
//  Functions & Helpers

function answer(id: string, content: string): Json {
	return {
		id,
		choices: [{ message: { content }, finish_reason: "stop" }],
		usage: { prompt_tokens: 100, completion_tokens: 10, cost: 0.001 },
	};
}

const run = (name: string, held: Json): CaseSource =>
	caseOf("engine.run")(name, {
		startMs: START,
		entries: [A, GO, BOX],
		keys: { a: KEY, go: KEY },
		rows: [LUNA, LOCAL_ROW],
		replies: REPLIES,
		usageIds: [],
		unfilled: [],
		listeners: [SCREEN],
		...held,
	});

const start = { kind: "start" };
const dispose = { kind: "dispose" };
const release = { kind: "release" };
const send = (model: string) => ({ kind: "send", model });
const check = (entry: string) => ({ kind: "check", entry });
const answers = (of: string, state: string) => ({ kind: "answers", of, state: { kind: state } });
const discover = (entry: string) => ({ kind: "discover", entry });
const list = (...entries: Json[]) => ({ kind: "list", entries });
const key = (id: string) => ({ kind: "key", id, answer: NEW_KEY });
const registry = (...rows: string[]) => ({ kind: "registry", rows });
const billed = (entry: string) => ({ kind: "billed", entry, source: "balance" });
const advance = (ms: number) => ({ kind: "advance", ms });
const hold = (at: "request" | "unfilled") => ({ kind: "hold", at });

/** A record made `ago` before the start. */
const unfilled = (id: string, ago: number, entry?: string): Json => ({
	id,
	generationId: "gen-old",
	at: START - ago,
	...(entry === undefined ? {} : { entry }),
});

/** A change of each port. */
const changes = [list(A, BOX), key("a"), registry(LUNA, OPUS)];

////////////////////////////////
//  Cases

export const engineCases: CaseSource[] = [
	run("a-request-is-served-and-its-stats-fill-the-record", {
		usageIds: ["u1", "u2", "u3"],
		steps: [send(LUNA), list(GO, A, BOX), send(LUNA), send(LOCAL_ROW), advance(7 * MINUTE)],
	}),
	run("a-key-change-reaches-the-next-request", { steps: [send(LUNA), key("a"), send(LUNA)] }),
	run("budget-changes-reach-the-parts", {
		budgets: { discover: { totalMs: 4321 }, reply: { totalMs: 54_321 } },
		steps: [discover("box"), send(LUNA)],
	}),

	run("a-key-state-that-turns-ok-lists-the-server-again", { steps: [check("box"), check("a")] }),
	run("an-unreachable-server-that-lists-its-models-is-checked-again", {
		steps: [answers("ollama", "unreachable"), check("box"), answers("ollama", "ok"), discover("box")],
	}),
	run("a-read-runs-on-the-engines-scheduler", { steps: [hold("request"), discover("box"), release] }),

	run("start-restores-once", {
		unfilled: [
			unfilled("kept", 10 * MINUTE, "a"),
			unfilled("no-stats", 10 * MINUTE, "go"),
			unfilled("left", 10 * MINUTE, "gone"),
			unfilled("unnamed", 10 * MINUTE),
		],
		steps: [start, start, advance(0)],
	}),

	run("signal-after-each-source", {
		steps: [
			list({ ...A, label: "Renamed" }, GO, BOX),
			list(GO, { ...A, label: "Renamed" }, BOX),
			key("unlisted"),
			check("a"),
			discover("box"),
			registry(LUNA),
			billed("a"),
		],
	}),
	run("signal-a-listener-that-fails-does-not-stop-the-others", {
		listeners: [{ name: "fails", does: "throw" }, SCREEN],
		steps: [registry(LUNA), { kind: "leave", name: "screen" }, registry(LUNA, OPUS)],
	}),

	run("dispose-before-start", {
		unfilled: [unfilled("kept", MINUTE, "a")],
		steps: [dispose, start, ...changes, dispose, advance(7 * MINUTE)],
	}),
	run("dispose-while-the-restore-waits", {
		unfilled: [unfilled("kept", MINUTE, "a")],
		steps: [hold("unfilled"), start, dispose, release, ...changes, advance(7 * MINUTE)],
	}),
	run("dispose-drops-a-restored-record", {
		unfilled: [unfilled("kept", MINUTE, "a")],
		steps: [start, dispose, start, advance(7 * MINUTE)],
	}),
	run("dispose-from-a-listener", {
		listeners: [{ name: "closes", does: "dispose" }, SCREEN],
		steps: [list({ ...A, label: "Renamed" }, GO, BOX), ...changes],
	}),

	run("a-list-read-with-an-old-key-is-read-again", {
		entries: [SERVER],
		keys: { server: KEY },
		steps: [hold("request"), discover("server"), key("server"), release],
	}),
	run("a-late-refresh-of-an-entry-added-again-does-nothing", {
		entries: [SERVER],
		steps: [
			answers("compatible", "unreachable"),
			hold("request"),
			discover("server"),
			list(),
			list(SERVER),
			answers("compatible", "ok"),
			release,
		],
	}),
];
