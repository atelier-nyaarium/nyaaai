// The one loop every check runs through.

import type { CheckVerdict, ModelRow } from "@nyaaai/contract/shapes/model";
import type { Check } from "@nyaaai/contract/shapes/settings";
import type { TestState } from "./types";

////////////////////////////////
//  Interfaces & Types

export type CacheMode = ModelRow["cache"];

export interface CheckPlan {
	modes: readonly CacheMode[];
	/** Passes at the first passing run; later runs and modes never start. */
	first?: true;
	attempt(mode: CacheMode): Promise<CheckVerdict>;
}

export interface CheckResult {
	verdict: CheckVerdict;
	/** The mode that passed a `first` check. */
	mode?: CacheMode;
}

/** What the loop reads and reports. */
export interface RunnerContext {
	state: TestState;
	report(): void;
	signal: AbortSignal;
	/** Runs per mode. */
	runs: number;
}

////////////////////////////////
//  Functions & Helpers

/** No check begun. */
export function freshState(): TestState {
	const none = () => ({ done: 0, passed: 0 });
	return {
		checks: { toolPlus: none(), recovery: none(), reasoning: none(), schema: none(), cache: none() },
		spent: 0,
		estimated: false,
	};
}

/** Errors end the run, never a verdict. */
export async function runCheck(ctx: RunnerContext, check: Check, plan: CheckPlan): Promise<CheckResult> {
	const counts = ctx.state.checks[check];
	const settle = (verdict: CheckVerdict, mode?: CacheMode): CheckResult => {
		counts.verdict = verdict;
		ctx.report();
		return mode === undefined ? { verdict } : { verdict, mode };
	};
	ctx.state.current = check;
	ctx.report();
	let applicable = 0;
	for (const mode of plan.modes) {
		for (let at = 0; at < ctx.runs; at++) {
			const verdict = await plan.attempt(mode);
			ctx.signal.throwIfAborted();
			counts.done++;
			if (verdict !== "n/a") applicable++;
			if (verdict === "pass") counts.passed++;
			ctx.report();
			if (plan.first && verdict === "pass") return settle("pass", mode);
		}
	}
	// No cache mode is not a failure.
	if (plan.first) return settle("n/a");
	return settle(applicable === 0 ? "n/a" : counts.passed === applicable ? "pass" : "fail");
}
