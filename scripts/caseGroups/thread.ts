import { appendFileSync, readFileSync } from "node:fs";
import { applyEvent, applyEvents, replay } from "@nyaaai/agentic/thread/apply";
import { branchOf } from "@nyaaai/agentic/thread/branch";
import { resourceKey, staleReads, visibleFilesOf } from "@nyaaai/agentic/thread/effects";
import { entryId, runsAbove, shownEntries, workingRun } from "@nyaaai/agentic/thread/entries";
import { appendThreadFile, readThreadFile, writeThreadFile } from "@nyaaai/agentic/thread/file";
import { historyOf, readTurns, turnsOf } from "@nyaaai/agentic/thread/fold";
import { handoffOf } from "@nyaaai/agentic/thread/handoff";
import { z } from "@nyaaai/contract/shape";
import { Handoff, HandoffRefusal } from "@nyaaai/contract/shapes/handoff";
import { History, VisibleFile } from "@nyaaai/contract/shapes/history";
import { Turn } from "@nyaaai/contract/shapes/step";
import { Thread } from "@nyaaai/contract/shapes/thread";
import { Replayed, ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { threadCases } from "../caseSources/thread";
import { branchCases } from "../caseSources/threadBranch";
import { effectCases } from "../caseSources/threadEffects";
import { foldCases } from "../caseSources/threadFold";
import { handoffCases } from "../caseSources/threadHandoff";
import { threadKindCases } from "../caseSources/threadKinds";
import { EMPTY } from "../caseSources/threadKit";

////////////////////////////////
//  Shapes

/** Missing thread means empty. */
const Start = { thread: Thread.exactOptional(), events: z.array(ThreadEvent) };

export const ThreadRefused = z.object({ at: z.int().min(0), refusal: ThreadRefusal });
export type ThreadRefused = z.infer<typeof ThreadRefused>;

////////////////////////////////
//  Functions & Helpers

function applied(input: { thread?: Thread; events: ThreadEvent[] }): { thread: Thread; refused: ThreadRefused[] } {
	const refused: ThreadRefused[] = [];
	let held = input.thread ?? EMPTY;
	for (const [at, event] of input.events.entries()) {
		const next = applyEvent(held, event);
		if (typeof next === "string") refused.push({ at, refusal: next });
		else held = next;
	}
	return { thread: held, refused };
}

////////////////////////////////
//  Group

export const thread = caseGroup("thread", {
	kinds: {
		apply: kind(z.object(Start), z.object({ thread: Thread, refused: z.array(ThreadRefused) }), applied),
		/** Every event or none. */
		applyAll: kind(
			z.object(Start),
			z.object({ thread: Thread, refusal: ThreadRefusal.exactOptional() }),
			(input) => {
				const start = input.thread ?? EMPTY;
				const next = applyEvents(start, input.events);
				return typeof next === "string" ? { thread: start, refusal: next } : { thread: next };
			},
		),
		/** Replays stored events. */
		replay: kind(
			z.object({ thread: Thread.exactOptional(), events: z.array(z.unknown()) }),
			z.object({ ...Replayed.shape }),
			(input) => replay(input.thread ?? EMPTY, input.events),
		),
		/** Simulates a torn append. */
		file: kind(
			z.object({ events: z.array(ThreadEvent), torn: z.string(), after: z.array(ThreadEvent) }),
			z.object({ text: z.string(), read: Replayed.nullable() }),
			async ({ events, torn, after }, context) => {
				const path = `${context.tmp()}/thread.jsonl`;
				await writeThreadFile(path, EMPTY);
				for (const event of events) await appendThreadFile(path, event);
				appendFileSync(path, torn);
				for (const event of after) await appendThreadFile(path, event);
				return { text: readFileSync(path, "utf8"), read: await readThreadFile(path) };
			},
			{ context: true },
		),
		/** Nothing to cover omits `runs`. */
		runsAbove: kind(
			z.object({ ...Start, rows: z.array(z.string()) }),
			z.object({ above: z.array(z.object({ row: z.string(), runs: z.array(z.string()).exactOptional() })) }),
			(input) => {
				const { thread: held } = applied(input);
				return {
					above: input.rows.map((row) => {
						const runs = runsAbove(held, row);
						return { row, ...(runs === null ? {} : { runs }) };
					}),
				};
			},
		),
		/** Entry ids in display order. */
		shown: kind(z.object(Start), z.object({ ids: z.array(z.string()) }), (input) => ({
			ids: shownEntries(applied(input).thread).flatMap((entry) => entryId(entry) ?? []),
		})),
		/** Missing branch omits `thread`. */
		branch: kind(
			z.object({ ...Start, rows: z.array(z.string()) }),
			z.object({ branches: z.array(z.object({ row: z.string(), thread: Thread.exactOptional() })) }),
			(input) => {
				const { thread: held } = applied(input);
				return {
					branches: input.rows.map((row) => {
						const branch = branchOf(held, row, { id: "b1", now: 99 });
						return { row, ...(branch === null ? {} : { thread: branch }) };
					}),
				};
			},
		),
		/** Folded call effects. */
		effects: kind(
			z.object(Start),
			z.object({
				targets: z.array(z.object({ call: z.string(), key: z.string().exactOptional() })),
				stale: z.array(z.string()),
				visible: z.array(VisibleFile),
			}),
			(input) => {
				const { thread: held } = applied(input);
				const history = historyOf(held);
				const targets = history.runs.flatMap((run) =>
					run.steps.flatMap((step) =>
						step.parts.flatMap((part) => {
							if (part.kind !== "call") return [];
							const key = resourceKey(part.effect);
							return [{ call: `${step.id}/${part.index}`, ...(key === undefined ? {} : { key }) }];
						}),
					),
				);
				const elided = new Set(history.covers.elided);
				return {
					targets,
					stale: staleReads(history.runs, elided, workingRun(held)?.id),
					visible: visibleFilesOf(history.runs, elided, history.restored),
				};
			},
		),
		handoff: kind(
			z.object({ ...Start, path: z.string().exactOptional(), maxBytes: z.int().min(0).exactOptional() }),
			z.object({ handoff: Handoff.exactOptional(), refusal: HandoffRefusal.exactOptional() }),
			({ path, maxBytes, ...input }) => {
				const made = handoffOf(applied(input).thread, {
					...(path === undefined ? {} : { path }),
					...(maxBytes === undefined ? {} : { maxBytes }),
				});
				return made.ok ? { handoff: made.handoff } : { refusal: made.reason };
			},
		),
		fold: kind(
			z.object(Start),
			z.object({
				history: History,
				reads: z.array(Turn),
				turns: z.array(Turn),
				refused: z.array(ThreadRefused),
			}),
			(input) => {
				const { thread: held, refused } = applied(input);
				const history = historyOf(held);
				return {
					history,
					reads: readTurns(history.restored),
					turns: turnsOf(history.runs, new Set(history.covers.elided)),
					refused,
				};
			},
		),
	},
	sources: casesFor("thread", [
		...threadCases,
		...foldCases,
		...branchCases,
		...effectCases,
		...handoffCases,
		...threadKindCases,
	]),
});
