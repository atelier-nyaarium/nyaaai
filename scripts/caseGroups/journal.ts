import { z } from "@nyaaai/contract/shape";
import type { Liveness, OwnerIdentity, SavedProcess, StaleFinder } from "@nyaaai/process/finders";
import { type JournalStore, ProcessJournal } from "@nyaaai/process/journal";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { journalCases } from "../caseSources/journal";

////////////////////////////////
//  Shapes

const JournalOwner = z.object({
	ownerId: z.string(),
	pid: z.int().min(0),
	created: z.string(),
	generation: z.int(),
});

const JournalRecord = z.object({
	marker: z.string(),
	pid: z.int().min(0).exactOptional(),
	created: z.string().exactOptional(),
	owner: JournalOwner,
});

const JournalLiveness = z.enum(["live", "dead", "unknown"]);

const JournalFound = z.union([
	z.literal("none"),
	z.object({ kill: z.array(z.int().min(0)), keep: z.array(z.string()) }),
]);

const JournalFinder = z.object({
	/** One entry a `find` call. */
	finds: z.array(JournalFound),
	/** A pid's creation stamp. */
	stamps: z.record(z.string(), z.string()),
});

const JournalStep = z.union([
	z.object({ reserve: z.literal(true) }),
	/** The marker of the step at this place, from 1. */
	z.object({ bind: z.int().min(1), pid: z.int().min(0) }),
	z.object({ retire: z.int().min(1) }),
	z.object({ sweep: z.literal(true) }),
]);

const JournalOutcome = z.union([
	z.object({ reserved: z.string() }),
	z.object({ bound: JournalRecord }),
	z.object({ retired: z.literal(true) }),
	z.object({ swept: z.int().min(0) }),
]);

////////////////////////////////
//  Functions & Helpers

const ownerOf = (owner: z.infer<typeof JournalOwner>): OwnerIdentity => ({ ...owner });

const recordOf = (record: z.infer<typeof JournalRecord>): SavedProcess => ({
	marker: record.marker,
	...(record.pid === undefined ? {} : { pid: record.pid }),
	...(record.created === undefined ? {} : { created: record.created }),
	owner: ownerOf(record.owner),
});

////////////////////////////////
//  Group

export const journal = caseGroup("journal", {
	shapes: {
		JournalOwner,
		JournalRecord,
		JournalLiveness,
		JournalFound,
		JournalFinder,
		JournalStep,
		JournalOutcome,
	},
	kinds: {
		/** One `ProcessJournal` over fake ports, driven by steps. */
		run: kind(
			z.object({
				owner: JournalOwner,
				records: z.array(JournalRecord),
				finder: JournalFinder.nullable(),
				liveness: z.record(z.string(), JournalLiveness),
				storeFails: z.literal(true).exactOptional(),
				steps: z.array(JournalStep).min(1),
			}),
			z.object({
				steps: z.array(JournalOutcome),
				killed: z.array(z.int().min(0)),
				records: z.array(JournalRecord),
			}),
			async (input, context) => {
				let records = input.records.map(recordOf);
				let bound: SavedProcess | undefined;
				const killed: number[] = [];
				const store: JournalStore = {
					async read() {
						if (input.storeFails === true) throw new Error("the store cannot be read");
						return records.map((record) => ({ ...record }));
					},
					async reserve(record) {
						records.push({ ...record });
					},
					async bind(record) {
						bound = { ...record };
						records = records.map((held) => (held.marker === record.marker ? { ...record } : held));
					},
					async retire(gone) {
						const marks = new Set(gone.map((record) => record.marker));
						records = records.filter((record) => !marks.has(record.marker));
					},
				};
				const plans = [...(input.finder?.finds ?? [])];
				const stamps = input.finder?.stamps ?? {};
				const finder: StaleFinder | null =
					input.finder === null
						? null
						: {
								async find(saved) {
									const plan = plans.shift();
									if (plan === undefined) throw new Error("the finder was asked too often");
									if (plan === "none") return null;
									return {
										kill: [...plan.kill],
										keep: saved.filter((record) => plan.keep.includes(record.marker)),
									};
								},
								async stamp(pid) {
									return stamps[String(pid)] ?? null;
								},
								kill(pid) {
									killed.push(pid);
								},
							};
				const liveness = async (owner: OwnerIdentity): Promise<Liveness> =>
					input.liveness[`${owner.ownerId}.${owner.generation}`] ?? "unknown";
				const held = new ProcessJournal({
					store,
					owner: ownerOf(input.owner),
					ids: context.ids,
					finder,
					liveness,
				});
				const answers: Array<z.infer<typeof JournalOutcome>> = [];
				const markers: string[] = [];
				const markerAt = (at: number): string => {
					const marker = markers[at - 1];
					if (marker === undefined) throw new Error(`step ${at} left no marker`);
					return marker;
				};
				for (const step of input.steps) {
					if ("reserve" in step) {
						const marker = await held.reserve();
						markers.push(marker);
						answers.push({ reserved: marker });
					} else if ("bind" in step) {
						bound = undefined;
						await held.bind(markerAt(step.bind), step.pid);
						if (bound === undefined) throw new Error("the journal did not bind");
						answers.push({ bound });
					} else if ("retire" in step) {
						await held.retire(markerAt(step.retire));
						answers.push({ retired: true });
					} else {
						answers.push({ swept: await held.sweep() });
					}
				}
				return { steps: answers, killed, records };
			},
			{ context: true },
		),
	},
	sources: casesFor("journal", journalCases),
});
