// Model tester cases. Run with bun scripts/cases.ts.

import type { CaseSource } from "../caseAdapter";
import { caseOf } from "./catalogKit";
import { call, finish, type Json, reasoned } from "./codecFixtures";
import { calls } from "./conversation";
import { A, failing, START, says, sse, USAGE } from "./lifecycleKit";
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

////////////////////////////////
//  Functions & Helpers

const ratio = (numerator: number, denominator: number): Json =>
	calls(["calculate_ratio", `{"numerator":${numerator},"denominator":${denominator}}`]);

const read = (path: string): Json => calls(["read_note", `{"path":"${path}"}`]);

/** A reasoned call to the ratio tool. */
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

/** Six Cache turns; each follow-up caches `cached(turn)` tokens. */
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
	run("run-reasoning-is-na-when-the-model-offers-no-effort", { only: ["reasoning"], runs: 1 }),
	run("run-schema-fails-on-a-wrong-number", {
		only: ["schema"],
		runs: 1,
		exchanges: [says('{"mood":"happy","response":"The ocean is deep.","favoriteNumber":41}')],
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
	run("run-a-run-owned-notice-ends-the-run-with-an-error", {
		only: ["toolPlus"],
		runs: 1,
		exchanges: [ratio(9, 3), failing(402)],
	}),
	run("run-an-unavailable-view-sends-nothing", { view: { ...VIEW, status: "noZdrHost" } }),
];
