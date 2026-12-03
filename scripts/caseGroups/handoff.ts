import { countedIds } from "@nyaaai/contract/id";
import { z } from "@nyaaai/contract/shape";
import { Handoff, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { steppedClock } from "@nyaaai/contract/time";
import { handoffOfClaude } from "@nyaaai/operator/claude/handoff";
import { handoffText } from "@nyaaai/operator/handoff";
import { openCodeSeed } from "@nyaaai/operator/opencode/seed";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { handoffCases } from "../caseSources/handoff";
import { BODIES, BodyOf } from "./sessionCut";

////////////////////////////////
//  Shapes

export const HandoffOfClaudeInput = z.object({
	lines: z.array(z.string()),
	secrets: z.array(z.string()).exactOptional(),
	/** Absent uses `sessionBody`. */
	bodyOf: BodyOf.exactOptional(),
	maxBytes: z.int().min(0).exactOptional(),
});
export type HandoffOfClaudeInput = z.infer<typeof HandoffOfClaudeInput>;

////////////////////////////////
//  Functions & Helpers

async function* each(rows: string[]): AsyncGenerator<string> {
	yield* rows;
}

////////////////////////////////
//  Group

export const handoff = caseGroup("handoff", {
	kinds: {
		ofClaude: kind(
			HandoffOfClaudeInput,
			z.object({ result: z.union([HandoffMade, HandoffRefused]) }),
			async ({ lines, bodyOf, ...options }) => ({
				result: await handoffOfClaude(each(lines), {
					path: "/sessions/old.jsonl",
					...options,
					...(bodyOf === undefined ? {} : { bodyOf: BODIES[bodyOf] }),
				}),
			}),
		),
		text: kind(z.object({ handoff: Handoff }), z.object({ text: z.string() }), (input) => ({
			text: handoffText(input.handoff),
		})),
		openCodeSeed: kind(
			z.object({
				handoff: Handoff,
				/** Ids append counts. */
				idPrefix: z.string(),
				nowMs: z.int(),
				folder: z.string(),
				model: z.object({ providerID: z.string(), id: z.string() }).exactOptional(),
				agent: z.string().exactOptional(),
			}),
			z.object({ text: z.string() }),
			({ handoff, idPrefix, nowMs, ...options }) => ({
				text: openCodeSeed(handoff, { ids: countedIds(idPrefix), clock: steppedClock(nowMs), ...options }),
			}),
		),
	},
	sources: casesFor("handoff", handoffCases),
});
