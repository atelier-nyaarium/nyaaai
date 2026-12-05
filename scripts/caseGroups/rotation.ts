import { budgetOf, floatingTokensOf, TokenEstimator, tightest, windowOf } from "@nyaaai/agentic/conversation/budget";
import { cutText, sharedRooms } from "@nyaaai/agentic/conversation/results";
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
		/** Null when a view is missing. */
		window: kind(
			z.object({ views: z.array(SizedView.nullable()).min(1) }),
			z.object({
				windows: z.array(
					z.object({
						promptTokens: z.number(),
						outputTokens: z.number(),
						budget: RotationBudget,
						floatingTokens: z.number(),
					}),
				),
				tightest: z.int().min(0).nullable(),
			}),
			({ views }) => {
				const windows = views.map((view) => {
					const budget = budgetOf(view ?? undefined);
					return { ...windowOf(view ?? undefined), budget, floatingTokens: floatingTokensOf(budget) };
				});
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
		/** Estimator defaults to four. */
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
		/** Each result's text held to its room. */
		cut: kind(
			z.object({ rows: z.array(z.object({ text: z.string(), room: z.int().min(0) })) }),
			z.object({ cuts: z.array(z.object({ text: z.string(), shown: z.int().min(0) })) }),
			({ rows }) => ({ cuts: rows.map(({ text, room }) => cutText(text, room)) }),
		),
		/** Rooms for results that land together. */
		rooms: kind(
			z.object({ lengths: z.array(z.int().min(0)), left: z.int().min(0) }),
			z.object({ rooms: z.array(z.int().min(0)) }),
			({ lengths, left }) => ({ rooms: sharedRooms(lengths, left) }),
		),
	},
	sources: casesFor("rotation", rotationCases),
});
