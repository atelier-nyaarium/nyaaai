// Model check plans.

import { fixedText, numberText, roundHalfUp } from "@nyaaai/contract/number";
import type { Check } from "@nyaaai/contract/shapes/settings";
import { ANALYSIS } from "../models/uses";
import {
	testerCacheQuestion,
	testerExampleResponse,
	testerRecovery,
	testerToolChain,
	testerTurnState,
} from "../prompts";
import { stepCalls } from "../thread/entries";
import { stepCost } from "../usage/cost";
import { type ModelTestContext, reasoned, textOf } from "./context";
import { CACHE_QUESTIONS, cacheOpening, OCEAN_SCHEMA, OCEANIC, OceanSchema, RECOVERED } from "./prompts";
import type { CheckPlan } from "./runner";

////////////////////////////////
//  Constants

const SCHEMA_MS = 120_000;

////////////////////////////////
//  Functions & Helpers

export const CHECK_PLANS: Record<Check, (ctx: ModelTestContext) => CheckPlan> = {
	toolPlus: ({ row, d, harnessTools, talk, failed }) => ({
		modes: [row.cache],
		attempt: async () => {
			const { tools, calls } = harnessTools();
			const ran = await talk({ tools }).send(testerToolChain({ ratio: d.tools.ratioTool }));
			const ok =
				ran.outcome.kind === "done" &&
				calls.filter((call) => call.ok).length >= 3 &&
				textOf(ran.steps.at(-1)).length > 0;
			return ok ? "pass" : failed("Tool+", ran, calls);
		},
	}),
	recovery: ({ row, d, harnessTools, talk, failed }) => ({
		modes: [row.cache],
		attempt: async () => {
			const { tools, calls } = harnessTools();
			const ran = await talk({ tools }).send(testerRecovery);
			const reads = calls.filter((call) => call.name === d.tools.noteTool);
			const refusedAt = reads.findIndex((call) => !call.ok);
			const ok =
				ran.outcome.kind === "done" &&
				refusedAt !== -1 &&
				reads.slice(refusedAt + 1).some((call) => call.ok) &&
				RECOVERED.test(textOf(ran.steps.at(-1)));
			return ok ? "pass" : failed("Bad-argument recovery", ran, calls);
		},
	}),
	// Unpinned: the finished turn proves the replay.
	reasoning: ({ row, d, reasons, hop, pins, harnessTools, talk, failed }) => ({
		modes: [row.cache],
		attempt: async () => {
			if (!reasons) return "n/a";
			pins?.pin(hop);
			try {
				const { tools, calls } = harnessTools();
				const ran = await talk({ tools, effort: "high" }).send(testerToolChain({ ratio: d.tools.ratioTool }));
				if (ran.outcome.kind !== "done") return failed("Reasoning passed back", ran, calls);
				if (!ran.steps.some((step) => stepCalls(step).length > 0 && reasoned(step))) return "n/a";
				const carried = ran.steps.slice(0, -1).some(reasoned) && (pins?.passedBack() ?? true);
				return carried ? "pass" : failed("Reasoning passed back", ran, calls);
			} finally {
				pins?.pin([]);
			}
		},
	}),
	schema: ({ row, d, signal, talk }) => ({
		modes: [row.cache],
		attempt: async () => {
			// Strict schema needs ZDR.
			if ((await d.tester.view(row, ANALYSIS, signal)).status !== "ok") return "fail";
			// One step: the first answer counts.
			const { answer } = await talk({ use: ANALYSIS, stepCap: 1 }).send(testerExampleResponse, {
				answer: { name: "Response", schema: OCEAN_SCHEMA },
				deadlineMs: d.schemaMs ?? SCHEMA_MS,
			});
			const held = OceanSchema.safeParse(answer);
			return held.success && held.data.favoriteNumber === 42 && OCEANIC.test(held.data.response)
				? "pass"
				: "fail";
		},
	}),
	cache: ({ d, view, log, talk, failed }) => ({
		modes: ["implicit", "explicit"],
		first: true,
		// Check reported cache growth.
		attempt: async (mode) => {
			// Nothing to compare unpriced.
			if (typeof view.price === "string") return "n/a";
			const held = talk({ cache: mode });
			const prompts = [cacheOpening(d.newId()), ...CACHE_QUESTIONS.map((name) => testerCacheQuestion({ name }))];
			const followUps: number[] = [];
			const spend = { paid: 0, full: 0, priced: true, estimated: false };
			for (const [at, prompt] of prompts.entries()) {
				const state = testerTurnState({ turn: numberText(at + 1), turns: numberText(prompts.length) });
				const ran = await held.send(prompt, { state });
				const taken = ran.steps;
				const cached = taken.reduce((total, step) => total + (step.tokens?.cached ?? 0), 0);
				const sent = taken.reduce((total, step) => total + (step.tokens?.input ?? 0), 0);
				const hosts = [
					...new Set(taken.flatMap(({ producer }) => (producer.host === undefined ? [] : [producer.host]))),
				];
				log(
					`Cache ${mode}, turn ${at + 1}${hosts.length === 0 ? "" : ` (${hosts.join(", ")})`}: ${cached} of ${sent} prompt tokens cached`,
				);
				for (const { tokens, cost } of taken) {
					// Check uncached host billing.
					const full = stepCost(
						tokens === undefined ? undefined : { input: tokens.input, output: tokens.output },
						view,
					);
					spend.paid += cost?.usd ?? 0;
					spend.estimated ||= cost?.estimated === true;
					spend.full += full.usd;
					spend.priced &&= full.usd > 0;
				}
				if (ran.outcome.kind !== "done") return failed("Cache", ran, []);
				if (at > 0) followUps.push(cached);
			}
			if (spend.priced)
				log(
					`Cache ${mode}: paid ${spend.estimated ? "about " : ""}$${fixedText(spend.paid, 4)} of about $${fixedText(spend.full, 4)} uncached, ${numberText(roundHalfUp((1 - spend.paid / spend.full) * 100))}% saved`,
				);
			const grew = followUps.some((cached, at) =>
				followUps.slice(0, at).some((earlier) => earlier > 0 && cached > earlier),
			);
			return grew ? "pass" : "fail";
		},
	}),
};
