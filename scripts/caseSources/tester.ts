// Model tester cases.

import { NoticeKind } from "@nyaaai/contract/shapes/provider";
import type { CaseSource } from "../caseAdapter";
import { caseOf } from "./catalogKit";
import { call, finish, type Json, reasoned } from "./codecFixtures";
import { calls } from "./conversation";
import { A, failing, overloaded, START, says, sse, USAGE } from "./lifecycleKit";
import { DONE_TEXT, frame } from "./transportKit";

////////////////////////////////
//  Constants

const ROW = "openrouter:fake/model-1";

const PRICED = {
	prompt: [1, 1],
	completion: [2, 2],
	tiers: [{ minPromptTokens: 0, prompt: 1, completion: 2 }],
};

const VIEW = { status: "ok", efforts: [], hosts: [], price: PRICED };

const NOTICE_KINDS = NoticeKind.options;

////////////////////////////////
//  Functions & Helpers

const ratio = (numerator: number, denominator: number): Json =>
	calls(["calculate_ratio", `{"numerator":${numerator},"denominator":${denominator}}`]);

const read = (path: string): Json => calls(["read_note", `{"path":"${path}"}`]);

/** Unpriced ratio call. */
const unpriced = (numerator: number, denominator: number): Json =>
	sse([
		frame(
			call(0, {
				id: "call_0",
				name: "calculate_ratio",
				args: `{"numerator":${numerator},"denominator":${denominator}}`,
			}),
		),
		frame(finish("tool_calls")),
		DONE_TEXT,
	]);

/** Tokens without a cost. */
const TOKENS = { prompt_tokens: 100, completion_tokens: 10 };

/** Ratio call billed by tokens. */
const counted = (numerator: number, denominator: number): Json =>
	sse([
		frame(
			call(0, {
				id: "call_0",
				name: "calculate_ratio",
				args: `{"numerator":${numerator},"denominator":${denominator}}`,
			}),
		),
		frame(finish("tool_calls", TOKENS)),
		DONE_TEXT,
	]);

/** Failure after billing. */
const billedFailure: Json = sse([
	frame({ id: "gen-3", error: { code: 402, message: "Out of credit." }, usage: USAGE }),
	DONE_TEXT,
]);

/** Reasoning ratio call. */
const reasonedRatio = (numerator: number, denominator: number): Json =>
	sse([
		frame(reasoned({ type: "reasoning.text", text: "Divide.", index: 0 })),
		frame(
			call(0, {
				id: "call_0",
				name: "calculate_ratio",
				args: `{"numerator":${numerator},"denominator":${denominator}}`,
			}),
		),
		frame(finish("tool_calls", USAGE)),
		DONE_TEXT,
	]);

const TOOL_PLUS = [ratio(9, 3), ratio(8, 2), ratio(3, 4), says("The ratio is 0.75.")];
const RECOVERY = [read("notes/todo.md"), read("notes/TODO.md"), says("The 2nd line is bar.")];
const REASONING = [reasonedRatio(9, 3), reasonedRatio(8, 2), reasonedRatio(3, 4), says("The ratio is 0.75.")];
const SCHEMA = [says('{"mood":"happy","response":"The ocean is deep.","favoriteNumber":42}')];

/** Six cache turns. */
const cacheTurns = (cached: (turn: number) => number): Json[] =>
	Array.from({ length: 6 }, (_, turn) =>
		says("It keeps a folder's daemon session.", {
			...USAGE,
			cost: 0.0002,
			prompt_tokens: 100 + 80 * turn,
			prompt_tokens_details: { cached_tokens: cached(turn) },
		}),
	);

const GROWS = cacheTurns((turn) => 80 * turn);
const FLAT = cacheTurns(() => 0);

const repeat = (times: number, replies: Json[]): Json[] => Array.from({ length: times }, () => replies).flat();

const run = (name: string, held: Json): CaseSource =>
	caseOf("tester.run")(name, {
		startMs: START,
		entry: A,
		id: ROW,
		listed: { label: "Fake 1", reasoning: false },
		view: VIEW,
		exchanges: [],
		...held,
	});

////////////////////////////////
//  Cases

export const testerCases: CaseSource[] = [
	run("run-every-check-passes-three-times", {
		view: { ...VIEW, efforts: ["low", "high"] },
		listed: { label: "Fake 1", reasoning: true },
		exchanges: [
			...repeat(3, TOOL_PLUS),
			...repeat(3, RECOVERY),
			...repeat(3, REASONING),
			...repeat(3, SCHEMA),
			...GROWS,
		],
	}),
	run("run-once-runs-each-check-one-time", {
		runs: 1,
		exchanges: [...TOOL_PLUS, ...RECOVERY, ...SCHEMA, ...GROWS],
	}),
	run("run-only-leaves-the-other-checks-na", { only: ["toolPlus"], runs: 1, exchanges: TOOL_PLUS }),
	run("run-recovery-fails-when-the-model-never-retries", {
		only: ["recovery"],
		runs: 1,
		exchanges: [read("notes/todo.md"), says("I could not find that note.")],
	}),
	run("run-recovery-passes-on-a-short-answer-naming-the-line", {
		only: ["recovery"],
		runs: 1,
		exchanges: [read("notes/todo.md"), read("notes/TODO.md"), says("Bar.")],
	}),
	run("run-recovery-refuses-an-inherited-property-as-a-note", {
		only: ["recovery"],
		runs: 1,
		exchanges: [read("toString"), read("notes/TODO.md"), says("The 2nd line is bar.")],
	}),
	run("run-reasoning-is-na-when-the-model-offers-no-effort", { only: ["reasoning"], runs: 1 }),
	run("run-schema-fails-on-a-wrong-number", {
		only: ["schema"],
		runs: 1,
		exchanges: [says('{"mood":"happy","response":"The ocean is deep.","favoriteNumber":41}')],
	}),
	run("run-tool-plus-passes-when-schema-fails", {
		only: ["toolPlus", "schema"],
		runs: 1,
		exchanges: [...TOOL_PLUS, says('{"mood":"happy","response":"The ocean is deep.","favoriteNumber":"42"}')],
	}),
	run("run-schema-fails-unsent-without-a-strict-host-and-tool-plus-passes", {
		only: ["toolPlus", "schema"],
		runs: 1,
		view: { ...VIEW, analysis: "noZdrHost" },
		exchanges: TOOL_PLUS,
	}),
	run("run-cache-passes-on-implicit", { only: ["cache"], exchanges: GROWS }),
	run("run-cache-passes-on-explicit-after-implicit-fails", {
		only: ["cache"],
		runs: 1,
		exchanges: [...FLAT, ...GROWS],
	}),
	run("run-cache-is-na-on-an-unpriced-view", { only: ["cache"], view: { ...VIEW, price: "unknown" } }),
	run("run-a-cancel-mid-run-ends-cancelled", {
		only: ["toolPlus"],
		runs: 1,
		cancelAt: 2,
		exchanges: TOOL_PLUS,
	}),
	run("run-a-cancel-during-schema-ends-cancelled", {
		runs: 1,
		cancelAt: 8,
		exchanges: [...TOOL_PLUS, ...RECOVERY, ...SCHEMA, ...GROWS],
	}),
	run("run-a-cancel-during-cache-ends-cancelled", {
		runs: 1,
		cancelAt: 11,
		exchanges: [...TOOL_PLUS, ...RECOVERY, ...SCHEMA, ...GROWS],
	}),
	run("run-an-overload-ends-the-run-without-a-retry", {
		only: ["toolPlus"],
		runs: 1,
		exchanges: [ratio(9, 3), overloaded],
	}),
	run("run-unpriced-usage-is-estimated-from-the-price", {
		only: ["toolPlus"],
		runs: 1,
		exchanges: [counted(9, 3), counted(8, 2), counted(3, 4), says("The ratio is 0.75.", TOKENS)],
	}),
	run("run-a-run-owned-notice-ends-the-run-with-an-error", {
		only: ["toolPlus"],
		runs: 1,
		exchanges: [ratio(9, 3), failing(402)],
	}),
	run("run-an-unavailable-view-sends-nothing", { view: { ...VIEW, status: "noZdrHost" } }),
	run("run-spend-adds-a-paid-step-and-a-billed-failure-and-skips-an-unpriced-step", {
		only: ["toolPlus"],
		runs: 1,
		exchanges: [ratio(9, 3), unpriced(8, 2), billedFailure],
	}),
	caseOf("tester.notices")("notices-every-kinds-owner-and-an-empty-run-owned-one", {
		notices: [...NOTICE_KINDS.map((kind) => ({ kind })), { kind: "streamFailed", status: "empty" }],
	}),
];
