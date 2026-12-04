import { budgetOf, TokenEstimator, tightest, windowOf } from "@nyaaai/agentic/conversation/budget";
import {
	capSummaryToBudget,
	chunksOf,
	mergeCoverage,
	planRotation,
	sameCoverage,
} from "@nyaaai/agentic/conversation/rotation";
import { NO_COVER } from "@nyaaai/agentic/thread/entries";
import { z } from "@nyaaai/contract/shape";
import { HistoryRun } from "@nyaaai/contract/shapes/history";
import { ModelView } from "@nyaaai/contract/shapes/model";
import { Coverage, CoveredMessage, CoveredStep } from "@nyaaai/contract/shapes/thread";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { rotationCases } from "../caseSources/rotation";

////////////////////////////////
//  Shapes

const SizedView = ModelView.pick({ promptLimit: true, price: true });

const RotationBudget = z.object({
	poolTokens: z.number(),
	keepTokens: z.number(),
	summaryTokens: z.number(),
	restoreTokens: z.number().exactOptional(),
});

const RotationPlan = z.object({
	summarize: z.array(HistoryRun),
	keep: z.array(HistoryRun),
	elide: z.array(z.string()),
	runs: z.array(z.string()),
	steps: z.array(CoveredStep),
	messages: z.array(CoveredMessage),
});

////////////////////////////////
//  Group

export const rotation = caseGroup("rotation", {
	kinds: {
		/** Each view's window and budget; null is no view. `tightest` indexes the views when none is null. */
		window: kind(
			z.object({ views: z.array(SizedView.nullable()).min(1) }),
			z.object({
				windows: z.array(
					z.object({ promptTokens: z.number(), outputTokens: z.number(), budget: RotationBudget }),
				),
				tightest: z.int().min(0).nullable(),
			}),
			({ views }) => {
				const windows = views.map((view) => ({
					...windowOf(view ?? undefined),
					budget: budgetOf(view ?? undefined),
				}));
				const sized = views.flatMap((view) => (view === null ? [] : [{ view }]));
				const [first, ...rest] = sized;
				return {
					windows,
					tightest:
						first === undefined || sized.length < views.length
							? null
							: views.indexOf(tightest([first, ...rest])),
				};
			},
		),
		/** A plan over the runs, and the coverage it merges into. The estimator starts at `charsPerToken`, else 4. */
		plan: kind(
			z.object({
				runs: z.array(HistoryRun),
				budget: RotationBudget,
				charsPerToken: z.number().exactOptional(),
				current: z.string(),
				locked: z.array(z.string()).exactOptional(),
				carried: z.number().exactOptional(),
				covers: Coverage.exactOptional(),
			}),
			z.object({ rotation: RotationPlan, coverage: Coverage, same: z.boolean() }),
			(input) => {
				const estimator = new TokenEstimator();
				if (input.charsPerToken !== undefined) estimator.observe(input.charsPerToken, 1);
				const plan = planRotation(
					input.runs,
					input.budget,
					estimator,
					input.current,
					input.locked,
					input.carried,
				);
				const covers = input.covers ?? NO_COVER;
				const coverage = mergeCoverage(covers, plan, input.runs, input.current);
				return { rotation: plan, coverage, same: sameCoverage(covers, coverage) };
			},
		),
		summaryCap: kind(
			z.object({ summary: z.string(), maxSize: z.int().min(0) }),
			z.object({ capped: z.string(), length: z.int().min(0) }),
			({ summary, maxSize }) => {
				const capped = capSummaryToBudget(summary, maxSize);
				return { capped, length: capped.length };
			},
		),
		chunks: kind(
			z.object({ text: z.string(), maxChars: z.number() }),
			z.object({ chunks: z.array(z.string()) }),
			({ text, maxChars }) => ({ chunks: chunksOf(text, maxChars) }),
		),
	},
	sources: casesFor("rotation", rotationCases),
});
