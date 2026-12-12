// Runs synthetic model checks.

import { roundHalfUp } from "@nyaaai/contract/number";
import type { ModelRow, TestRecord } from "@nyaaai/contract/shapes/model";
import type { Check } from "@nyaaai/contract/shapes/settings";
import { dayKey } from "@nyaaai/contract/time";
import { MODELS } from "../models/curated";
import { parseRowKey, servedIdOf, shownId } from "../models/rowKey";
import { CHAT } from "../models/uses";
import { CHECKS } from "../settings/browser";
import { CHECK_PLANS } from "./checks";
import { createContext } from "./context";
import { type CheckResult, freshState, runCheck } from "./runner";
import type { ModelTestDeps, ModelTestResult, ModelTestRun } from "./types";

////////////////////////////////
//  Functions & Helpers

/** Only a completed run carries a record. */
export async function testModel(id: string, run: ModelTestRun, d: ModelTestDeps): Promise<ModelTestResult> {
	const { signal } = run;
	const log = d.log ?? (() => {});
	const state = freshState();

	try {
		const { kind } = d.incarnation.entry;
		const identity = parseRowKey(id);
		if (identity === undefined || identity.kind === "curated") throw new Error(`${id} is not a tested row.`);
		const served = servedIdOf(identity);
		const listed = await d.tester.listed(served, signal);
		const row: ModelRow = MODELS.find((candidate) => candidate.bindings[kind]?.id === served) ?? {
			key: id,
			bindings: { [kind]: { id: served } },
			family: id,
			label: listed?.label ?? shownId(identity),
			reasoning: listed?.reasoning ?? false,
			schema: false,
			cache: "implicit",
			verified: "",
			verifiedPrice: { prompt: 0, completion: 0 },
			identity,
		};
		const view = await d.tester.view(row, CHAT, signal);
		if (view.status !== "ok") return { kind: "unavailable", status: view.status };

		// Unbilled on failure; any level, high resolves down.
		const reasons = view.efforts.some((effort) => effort !== "none");
		const pins = d.tester.pins?.();
		const hop = reasons && pins !== undefined ? await pins.hop(served, view, signal) : [];
		if (reasons && pins !== undefined)
			log(`Hop: ${hop.length === 0 ? "none, fewer than two zero-retention providers" : hop.join(", ")}`);

		const ctx = createContext({ id, row, view, reasons, hop, pins, run, d, state });
		const results = {} as Record<Check, CheckResult>;
		for (const check of CHECKS)
			results[check] =
				run.only === undefined || run.only.includes(check)
					? await runCheck(ctx, check, CHECK_PLANS[check](ctx))
					: { verdict: "n/a" };

		// Only a listed price counts.
		const priced = typeof view.price === "object" ? view.price : undefined;
		const date = dayKey(d.now());
		if (date === undefined) throw new Error("The clock gave no date.");
		const record: TestRecord = {
			label: row.label,
			date,
			cost: roundHalfUp(state.spent * 1e6) / 1e6,
			...(state.estimated ? { estimated: true } : {}),
			checks: {
				toolPlus: results.toolPlus.verdict,
				recovery: results.recovery.verdict,
				reasoning: results.reasoning.verdict,
				schema: results.schema.verdict,
			},
			reasoning: view.efforts.length > 0,
			cache: results.cache.mode ?? "none",
			verifiedPrice: { prompt: priced?.prompt[1] ?? 0, completion: priced?.completion[1] ?? 0 },
		};
		return { kind: "completed", record };
	} catch (error) {
		if (signal.aborted) return { kind: "cancelled" };
		throw error;
	}
}
