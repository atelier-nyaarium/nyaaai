// Model test run context.

import { stringifyJson } from "@nyaaai/contract/json";
import type { AnswerSpec, TurnResult } from "@nyaaai/contract/shapes/conversation";
import type { Notice } from "@nyaaai/contract/shapes/health";
import type { ModelRow, ModelUse, ModelView } from "@nyaaai/contract/shapes/model";
import type { NoticeKind } from "@nyaaai/contract/shapes/provider";
import type { Effort } from "@nyaaai/contract/shapes/step";
import type { KnownEntry, StepEntry } from "@nyaaai/contract/shapes/thread";
import type { CallTag } from "@nyaaai/contract/shapes/usage";
import { headOf } from "@nyaaai/contract/text";
import { open } from "../conversation/conversation";
import { RequestLifecycle } from "../lifecycle/lifecycle";
import { CHAT } from "../models/uses";
import type { Pins, ProviderKind } from "../provider/kind";
import { type Catalog, servedBy } from "../provider/resolver";
import { emptyThread, entryRun, knownEntries, ruled, stepCalls } from "../thread/entries";
import { TESTER_SYSTEM } from "./prompts";
import type { CacheMode, RunnerContext } from "./runner";
import type { ModelTestDeps, ModelTestRun, TalkTools, TestState } from "./types";

////////////////////////////////
//  Interfaces & Types

/** Ends the run. */
export class NoticeError extends Error {
	constructor(readonly notice: Notice) {
		super(notice.message ?? notice.kind);
		this.name = "NoticeError";
	}
}

/** A turn's end as the model's doing; run-ending ends throw instead. */
type Ended = { kind: "done" } | { kind: "capped" } | { kind: "notice"; notice: Notice };

export interface Turn {
	outcome: Ended;
	/** This turn's steps. */
	steps: StepEntry[];
	/** Checked against the schema sent. */
	answer?: unknown;
}

interface TalkOptions {
	tools?: TalkTools;
	effort?: Effort;
	cache?: CacheMode;
	/** Chat by default. */
	use?: ModelUse;
	stepCap?: number;
}

/** One unsaved conversation. */
export interface Talk {
	send(prompt: string, o?: { state?: string; answer?: AnswerSpec; deadlineMs?: number }): Promise<Turn>;
}

export interface HarnessCall {
	name: string;
	ok: boolean;
}

export interface ModelTestContext extends RunnerContext {
	id: string;
	row: ModelRow;
	/** The Chat view. */
	view: ModelView;
	/** The model offers high effort. */
	reasons: boolean;
	/** Two zero-retention hosts to alternate; empty when fewer serve it. */
	hop: readonly string[];
	d: ModelTestDeps;
	tag(): CallTag;
	log(line: string): void;
	/** Absent where the kind does not route across hosts. */
	pins?: Pins;
	harnessTools(): { tools: TalkTools; calls: HarnessCall[] };
	talk(o?: TalkOptions): Talk;
	failed(name: string, ran: Turn, calls: readonly HarnessCall[]): "fail";
}

////////////////////////////////
//  Constants

/** Runs per check. */
export const RUNS = 3;

const TURN_MS = 300_000;

/** A looping model fails its check. */
const MAX_STEPS = 8;

/** A wrong record is permanent, so only the model's failures score. */
const NOTICE_OWNER: Record<NoticeKind, "model" | "run"> = {
	refused: "model",
	badRequest: "model",
	outputCut: "model",
	keyMissing: "run",
	keyRejected: "run",
	spendLimit: "run",
	retriesExhausted: "run",
	providerOverloaded: "run",
	streamFailed: "run",
	noZdrHost: "run",
	modelRetired: "run",
	modelUnavailable: "run",
	unreachable: "run",
	noModel: "run",
	historyDropped: "run",
	contextLength: "run",
};

////////////////////////////////
//  Functions & Helpers

/** The model's doing: its kind says so, or replies stayed empty. */
export function modelsNotice(notice: Notice): boolean {
	return NOTICE_OWNER[notice.kind] === "model" || notice.status === "empty";
}

export function textOf(step: StepEntry | undefined): string {
	return (step?.parts ?? []).flatMap((part) => (part.kind === "text" ? [part.text] : [])).join("");
}

export const reasoned = (step: StepEntry): boolean => step.parts.some((part) => part.kind === "thought");

export function createContext(i: {
	id: string;
	row: ModelRow;
	view: ModelView;
	reasons: boolean;
	hop: readonly string[];
	pins: Pins | undefined;
	run: ModelTestRun;
	d: ModelTestDeps;
	state: TestState;
}): ModelTestContext {
	const { id, row, pins, run, d, state } = i;
	const { signal } = run;
	const log = d.log ?? (() => {});
	const report = () => run.progress?.(structuredClone(state));
	const kind: ProviderKind =
		pins === undefined
			? d.kind
			: { ...d.kind, codec: (view, entry, deps) => pins.wrap(d.kind.codec(view, entry, deps)) };
	const catalogWith = (cache: ModelRow["cache"] = row.cache): Catalog => ({
		view: async (model: string, use: ModelUse = CHAT) => {
			if (model !== id) return undefined;
			const joined = await d.tester.view(row, use, signal);
			return { ...joined, row: { ...joined.row, cache }, cache };
		},
	});
	// Tests run ungated.
	const lifecycle = new RequestLifecycle({
		scheduler: d.scheduler,
		...(d.meter === undefined ? {} : { meter: d.meter }),
	});
	const tag = (): CallTag => ({ feature: "tester", ...(state.current === undefined ? {} : { lane: state.current }) });
	const harnessTools = () => {
		const calls: HarnessCall[] = [];
		const held = d.tools.tools();
		const tools: TalkTools = {
			listings: () => held.listings(),
			call: async (call, callSignal) => {
				const answer = await held.call(call, callSignal);
				const ok = !answer.result.isError;
				calls.push({ name: call.tool, ok });
				if (!ok) log(`  ${headOf(stringifyJson(call.input), 160)} -> ${headOf(answer.result.text, 200)}`);
				return answer;
			},
		};
		return { tools, calls };
	};
	const talk = (o: TalkOptions = {}): Talk => {
		let state: string | null = null;
		const held = open({
			engine: {
				resolver: {
					// Tests run on zero-retention hosts.
					routes: servedBy({
						incarnation: d.incarnation,
						kind,
						transport: d.transport,
						catalog: catalogWith(o.cache),
						deps: d.deps,
						zdrOnly: () => true,
					}),
				},
				lifecycle,
			},
			host: {
				store: async () => {},
				seen: async () => {},
				state: async () => (state === null ? [] : [{ lines: [state] }]),
				call: async (call, callSignal) => {
					if (o.tools === undefined) throw new Error("No tools in this test.");
					return o.tools.call(call, callSignal);
				},
			},
			scheduler: d.scheduler,
			ids: { newId: d.newId },
			thread: emptyThread({
				id: d.newId(),
				at: d.now(),
				model: id,
				...(o.effort === undefined ? {} : { effort: o.effort }),
			}),
			options: {
				use: o.use ?? CHAT,
				tag: tag(),
				sections: [...TESTER_SYSTEM],
				rules: [],
				reminders: true,
				tools: o.tools?.listings() ?? [],
				stepCap: o.stepCap ?? MAX_STEPS,
			},
		});
		return {
			send: async (prompt, asked = {}) => {
				signal.throwIfAborted();
				state = asked.state ?? null;
				const stop = () => held.interrupt();
				signal.addEventListener("abort", stop, { once: true });
				const sent = await held
					.send(
						{ text: prompt },
						{
							deadlineMs: asked.deadlineMs ?? d.turnMs ?? TURN_MS,
							...(asked.answer === undefined ? {} : { answer: asked.answer }),
						},
					)
					.finally(() => signal.removeEventListener("abort", stop));
				if (!sent.ok) throw new Error(`The turn was refused: ${sent.refusal}.`);
				const { result } = sent;
				const entries = knownEntries(held.current()).filter((entry) => entryRun(entry) === result.runId);
				for (const entry of entries.filter(ruled("spend", true))) {
					if (entry.cost === undefined) continue;
					i.state.spent += entry.cost.usd;
					i.state.estimated ||= entry.cost.estimated;
				}
				report();
				return {
					outcome: ended(result, entries),
					steps: entries.filter((entry) => entry.kind === "step"),
					...(result.answer === undefined ? {} : { answer: result.answer }),
				};
			},
		};
	};
	/** Decides once whose outcome a turn's end is. */
	function ended(result: TurnResult, entries: readonly KnownEntry[]): Ended {
		if (result.outcome === "done") return { kind: "done" };
		if (result.outcome === "schemaFailed") return { kind: "capped" };
		if (result.outcome === "stopped") {
			signal.throwIfAborted();
			// Host stalls are distinct.
			if (result.stopped !== "stepCap") throw new Error("A turn ran past its deadline.");
			return { kind: "capped" };
		}
		const last = entries.findLast((entry) => entry.kind === "notice");
		if (last === undefined) throw new Error("A turn failed without a notice.");
		if (!modelsNotice(last.notice)) throw new NoticeError(last.notice);
		return { kind: "notice", notice: last.notice };
	}
	const failed = (name: string, ran: Turn, calls: readonly HarnessCall[]): "fail" => {
		const shape = ran.steps.map((step) => ({
			calls: stepCalls(step).map((call) => call.tool),
			text: textOf(step).length,
			reasoning: reasoned(step),
		}));
		const said = headOf(textOf(ran.steps.at(-1)), 160);
		log(`${name}: ${stringifyJson({ outcome: ran.outcome, calls, steps: shape, said })}`);
		return "fail";
	};
	return {
		id,
		row,
		view: i.view,
		reasons: i.reasons,
		hop: i.hop,
		d,
		state,
		tag,
		signal,
		runs: run.runs ?? RUNS,
		report,
		log,
		...(pins === undefined ? {} : { pins }),
		harnessTools,
		talk,
		failed,
	};
}
