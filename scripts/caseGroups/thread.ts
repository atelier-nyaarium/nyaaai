import { appendFileSync, readFileSync } from "node:fs";
import { applyEvent, applyEvents, replay } from "@nyaaai/agentic/thread/apply";
import { branchOf } from "@nyaaai/agentic/thread/branch";
import { resourceKey, staleReads, visibleFilesOf } from "@nyaaai/agentic/thread/effects";
import { planCut, workingRun } from "@nyaaai/agentic/thread/entries";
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
import { EMPTY } from "../caseSources/threadKit";

////////////////////////////////
//  Shapes

/** Absent starts from an empty thread `t1`. */
const Start = { thread: Thread.exactOptional(), events: z.array(ThreadEvent) };

export const ThreadRefused = z.object({ at: z.int().min(0), refusal: ThreadRefusal });
export type ThreadRefused = z.infer<typeof ThreadRefused>;

////////////////////////////////
//  Functions & Helpers

/** Each event in turn. A refused one changes nothing and is listed by its place. */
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
		/** Stored events as a host reads them back. */
		replay: kind(
			z.object({ thread: Thread.exactOptional(), events: z.array(z.unknown()) }),
			z.object({ ...Replayed.shape }),
			(input) => replay(input.thread ?? EMPTY, input.events),
		),
		/** A file's text and what it reads back as. `torn` is a write cut short after `events`. */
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
		/** Where a cut at each row would reach. No `through` refuses it. */
		planCut: kind(
			z.object({ ...Start, rows: z.array(z.string()) }),
			z.object({ plans: z.array(z.object({ row: z.string(), through: z.string().exactOptional() })) }),
			(input) => {
				const { thread: held } = applied(input);
				return {
					plans: input.rows.map((row) => {
						const through = planCut(held, row);
						return { row, ...(through === null ? {} : { through }) };
					}),
				};
			},
		),
		/** A branch `b1` at time 99 through each row. No `thread` refuses it. */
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
		/** What the folded history's calls touched: each shown call's target, the stale reads, the files in view. */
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
		/** The record the events leave, as the handoff a CLI session is seeded with. */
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
		/** The fold of the record the events leave, and the turns a request carries. */
		fold: kind(
			z.object({ ...Start, thoughts: z.boolean() }),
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
					turns: turnsOf(history.runs, new Set(history.covers.elided), input.thoughts),
					refused,
				};
			},
		),
	},
	sources: casesFor("thread", [...threadCases, ...foldCases, ...branchCases, ...effectCases, ...handoffCases]),
});
