import { describe, expect, test } from "bun:test";
import type { CheckVerdict } from "@nyaaai/contract/shapes/model";
import { type CheckPlan, freshState, type RunnerContext, runCheck } from "../modelTest/runner";
import type { TestState } from "../modelTest/types";

////////////////////////////////
//  Fixtures

function context(signal = new AbortController().signal) {
	const state = freshState();
	const reports: TestState[] = [];
	const ctx: RunnerContext = { state, report: () => reports.push(structuredClone(state)), signal, runs: 3 };
	return { ctx, state, reports };
}

/** Answers verdicts in order, recording each mode asked. */
function plan(verdicts: readonly CheckVerdict[], extra: Partial<CheckPlan> = {}) {
	const asked: string[] = [];
	let at = 0;
	const made: CheckPlan = {
		modes: ["implicit"],
		attempt: async (mode) => {
			asked.push(mode);
			return verdicts[at++] ?? "fail";
		},
		...extra,
	};
	return { plan: made, asked };
}

////////////////////////////////
//  Tests

describe("runCheck", () => {
	test("a check passes only when every applicable run passes; all n/a reads n/a", async () => {
		const verdictOf = async (verdicts: readonly CheckVerdict[]) =>
			(await runCheck(context().ctx, "toolPlus", plan(verdicts).plan)).verdict;
		expect([
			await verdictOf(["pass", "pass", "pass"]),
			await verdictOf(["pass", "n/a", "pass"]),
			await verdictOf(["pass", "fail", "pass"]),
			await verdictOf(["n/a", "n/a", "n/a"]),
		]).toEqual(["pass", "pass", "fail", "n/a"]);
	});

	test("a first-pass check stops at its first passing run and names the mode; none passing reads n/a", async () => {
		const { ctx, reports } = context();
		const passing = plan(["fail", "fail", "fail", "fail", "pass", "pass"], {
			modes: ["implicit", "explicit"],
			first: true,
		});
		const passed = await runCheck(ctx, "cache", passing.plan);
		const none = plan([], { modes: ["implicit", "explicit"], first: true });
		const missed = await runCheck(context().ctx, "cache", none.plan);
		expect({
			passed,
			asked: passing.asked,
			last: reports.at(-1)?.checks.cache,
			missed,
			missedAsked: none.asked.length,
		}).toEqual({
			passed: { verdict: "pass", mode: "explicit" },
			asked: ["implicit", "implicit", "implicit", "explicit", "explicit"],
			last: { done: 5, passed: 1, verdict: "pass" },
			missed: { verdict: "n/a" },
			missedAsked: 6,
		});
	});

	test("progress names the check and counts each run as it ends", async () => {
		const { ctx, reports } = context();
		await runCheck(ctx, "recovery", plan(["pass", "fail", "pass"]).plan);
		expect(reports.map((report) => [report.current, report.checks.recovery])).toEqual([
			["recovery", { done: 0, passed: 0 }],
			["recovery", { done: 1, passed: 1 }],
			["recovery", { done: 2, passed: 1 }],
			["recovery", { done: 3, passed: 2 }],
			["recovery", { done: 3, passed: 2, verdict: "fail" }],
		]);
	});

	test("an abort during a run throws and leaves no verdict", async () => {
		const abort = new AbortController();
		const { ctx, state } = context(abort.signal);
		const aborting: CheckPlan = {
			modes: ["implicit"],
			attempt: async () => {
				abort.abort();
				return "pass";
			},
		};
		await expect(runCheck(ctx, "schema", aborting)).rejects.toThrow();
		expect(state.checks.schema).toEqual({ done: 0, passed: 0 });
	});
});
