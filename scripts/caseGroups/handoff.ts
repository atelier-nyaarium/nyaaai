import { handoffText } from "@nyaaai/contract/handoff";
import { countedIds } from "@nyaaai/contract/id";
import { handoffSource } from "@nyaaai/contract/prompts";
import { z } from "@nyaaai/contract/shape";
import { Handoff, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { steppedClock } from "@nyaaai/contract/time";
import { handoffOfClaude } from "@nyaaai/operator/claude/handoff";
import { claudeSeed, claudeSessionPlace } from "@nyaaai/operator/claude/seed";
import { handoffOfCopilot } from "@nyaaai/operator/copilot/handoff";
import { copilotSeed } from "@nyaaai/operator/copilot/seed";
import { handoffOfOpenCode } from "@nyaaai/operator/opencode/handoff";
import { openCodeSeed } from "@nyaaai/operator/opencode/seed";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { handoffCases } from "../caseSources/handoff";
import { codexSeedKind, codexThereAndBack, ofCodex } from "./codexKit";
import { BODIES, BodyOf } from "./sessionCut";

////////////////////////////////
//  Shapes

export const HandoffOfClaudeInput = z.object({
	lines: z.array(z.string()),
	/** Absent uses `sessionBody`. */
	bodyOf: BodyOf.exactOptional(),
	maxBytes: z.int().min(0).exactOptional(),
});
export type HandoffOfClaudeInput = z.infer<typeof HandoffOfClaudeInput>;

export const HandoffCli = z.enum(["claude", "openCode", "copilot", "codex"]);
export type HandoffCli = z.infer<typeof HandoffCli>;

////////////////////////////////
//  Constants

const PATH = "/sessions/old.jsonl";

////////////////////////////////
//  Functions & Helpers

/** Each kind needs its own shape. */
const readResult = () => z.object({ result: z.union([HandoffMade, HandoffRefused]) });

async function* each(rows: string[]): AsyncGenerator<string> {
	yield* rows;
}

/** The events Copilot's import makes of a seed. */
const copilotImport = (seed: string): string[] =>
	seed
		.split("\n")
		.filter((line) => line !== "")
		.map((line) => {
			const row = JSON.parse(line);
			if (row.type === "session")
				return { type: "session.start", data: { sessionId: row.externalId, copilotVersion: "1.0.117" } };
			const { id, timestamp } = row;
			if (row.type === "tool-call") {
				const data = { toolCallId: id, toolName: row.name, arguments: row.arguments };
				return { type: "tool.execution_start", data, id, timestamp };
			}
			if (row.type === "tool-result") {
				const said = row.success ? { result: { content: row.content } } : { error: row.error };
				const data = { toolCallId: row.toolCallId, success: row.success, ...said };
				return { type: "tool.execution_complete", data, id, timestamp };
			}
			const data = { messageId: id, content: row.content[0].text };
			return { type: `${row.role}.message`, data, id, timestamp };
		})
		.map((row) => JSON.stringify(row));

/** Writes a session, then reads it. */
async function moved(cli: HandoffCli, handoff: Handoff): Promise<HandoffMade | HandoffRefused> {
	const made = { ids: countedIds("id-"), clock: steppedClock(1_794_535_200_000), folder: "/work" };
	const options = { path: PATH };
	if (cli === "openCode") return handoffOfOpenCode(openCodeSeed(handoff, made), options);
	if (cli === "codex") return codexThereAndBack(handoff);
	if (cli === "claude") return handoffOfClaude(each(claudeSeed(handoff, made).text.split("\n")), options);
	return handoffOfCopilot(each(copilotImport(copilotSeed(handoff, made))), options);
}

////////////////////////////////
//  Group

export const handoff = caseGroup("handoff", {
	kinds: {
		ofClaude: kind(HandoffOfClaudeInput, readResult(), async ({ lines, bodyOf, ...options }) => ({
			result: await handoffOfClaude(each(lines), {
				path: PATH,
				...options,
				...(bodyOf === undefined ? {} : { bodyOf: BODIES[bodyOf] }),
			}),
		})),
		ofOpenCode: kind(z.object({ text: z.string() }), readResult(), ({ text }) => ({
			result: handoffOfOpenCode(text, { path: PATH }),
		})),
		ofCopilot: kind(z.object({ lines: z.array(z.string()) }), readResult(), async ({ lines }) => ({
			result: await handoffOfCopilot(each(lines), { path: PATH }),
		})),
		ofCodex,
		codexSeed: codexSeedKind,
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
		claudeSeed: kind(
			z.object({ handoff: Handoff, idPrefix: z.string(), nowMs: z.int(), folder: z.string() }),
			z.object({ sessionId: z.string(), text: z.string() }),
			({ handoff, idPrefix, nowMs, folder }) =>
				claudeSeed(handoff, { ids: countedIds(idPrefix), clock: steppedClock(nowMs), folder }),
		),
		claudePlace: kind(
			z.object({ folder: z.string(), sessionId: z.string() }),
			z.object({ place: z.string().nullable() }),
			({ folder, sessionId }) => ({ place: claudeSessionPlace(folder, sessionId) ?? null }),
		),
		copilotSeed: kind(
			z.object({ handoff: Handoff, idPrefix: z.string(), nowMs: z.int() }),
			z.object({ text: z.string() }),
			({ handoff, idPrefix, nowMs }) => ({
				text: copilotSeed(handoff, { ids: countedIds(idPrefix), clock: steppedClock(nowMs) }),
			}),
		),
		thereAndBack: kind(
			z.object({ cli: HandoffCli, handoff: Handoff }),
			readResult().extend({
				/** Whether a second move adds its source alone. */
				settled: z.boolean(),
			}),
			async ({ cli, handoff }) => {
				const result = await moved(cli, handoff);
				if (!result.ok) return { result, settled: false };
				const again = await moved(cli, result.handoff);
				const summary = `${result.handoff.summary}\n\n${handoffSource({ path: PATH })}`;
				const expected = { ...result, handoff: { ...result.handoff, summary } };
				return { result, settled: JSON.stringify(again) === JSON.stringify(expected) };
			},
		),
	},
	sources: casesFor("handoff", handoffCases),
});
