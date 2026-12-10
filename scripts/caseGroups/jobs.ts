// Job manager cases: background commands a host owns.

import { z } from "@nyaaai/contract/shape";
import { steppedClock } from "@nyaaai/contract/time";
import { type Job, type JobEnd, type JobJournal, type JobRead, Jobs } from "@nyaaai/process/jobs";
import { CASE_NOW_MS } from "@nyaaai/testkit/caseContext";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { jobsCases } from "../caseSources/jobs";

////////////////////////////////
//  Shapes

const JobCaps = z.object({
	outputBytes: z.int().min(0).exactOptional(),
	running: z.int().min(0).exactOptional(),
	ended: z.int().min(0).exactOptional(),
	graceMs: z.int().min(0).exactOptional(),
	shutdownGraceMs: z.int().min(0).exactOptional(),
});

const JobEndView = z.union([
	z.object({ how: z.literal("exited"), code: z.int().nullable() }),
	z.object({ how: z.literal("signaled"), signal: z.int() }),
	z.object({ how: z.literal("stopped") }),
	z.object({ how: z.literal("lost") }),
]);

const JobView = z.object({
	id: z.string(),
	owner: z.string(),
	command: z.string(),
	folder: z.string(),
	marker: z.string(),
	state: z.enum(["running", "stopping", "ended"]),
	end: JobEndView.exactOptional(),
	startedMs: z.int(),
	endedMs: z.int().exactOptional(),
	lines: z.int().min(0),
	bytes: z.int().min(0),
	input: z.enum(["open", "closed"]).exactOptional(),
	outputStamped: z.boolean(),
});

const JobReadView = z.object({
	parts: z.array(z.object({ stream: z.enum(["out", "err"]), text: z.string() })),
	next: z.int().min(0),
	dropped: z.int().min(0),
	start: z.int().min(0),
	end: z.int().min(0),
});

const JobOutputView = z.object({
	text: z.string(),
	droppedLines: z.int().min(0),
	lines: z.int().min(0),
	bytes: z.int().min(0),
});

const JobRefusal = z.enum(["tooMany", "launchFailed", "uncontained", "closed", "journalFailed"]);

const JobStep = z.union([
	z.object({
		start: z.object({
			owner: z.string(),
			command: z.string(),
			stdin: z.literal("pipe").exactOptional(),
		}),
	}),
	z.object({ wait: z.string() }),
	z.object({ read: z.string(), cursor: z.int().min(0), max: z.int().min(0) }),
	z.object({ output: z.string() }),
	z.object({ write: z.string(), text: z.string() }),
	z.object({ closeInput: z.string() }),
	z.object({ stop: z.string() }),
	z.object({ stopWhere: z.string() }),
	z.object({ list: z.string() }),
	z.object({ get: z.string() }),
	z.object({ dispose: z.literal(true) }),
]);

const JobOutcome = z.union([
	z.object({ started: z.union([JobView, z.object({ refused: JobRefusal })]) }),
	z.object({ waited: z.string() }),
	z.object({ read: z.union([JobReadView, z.literal("unknown")]) }),
	z.object({ output: z.union([JobOutputView, z.literal("unknown")]) }),
	z.object({ written: z.union([z.boolean(), z.literal("unknown")]) }),
	z.object({ closedInput: z.union([z.string(), z.literal("unknown")]) }),
	z.object({ stopped: z.union([JobView, z.literal("unknown")]) }),
	z.object({ stopWhere: z.array(JobView) }),
	z.object({ list: z.array(JobView) }),
	z.object({ get: z.union([JobView, z.literal("unknown")]) }),
	z.object({ disposed: z.literal(true) }),
]);

////////////////////////////////
//  Functions & Helpers

function view(job: Job): z.infer<typeof JobView> {
	return {
		id: job.id,
		owner: job.owner,
		command: job.command,
		folder: job.folder,
		marker: job.marker,
		state: job.state,
		...(job.end === undefined ? {} : { end: job.end }),
		startedMs: job.startedMs,
		...(job.endedMs === undefined ? {} : { endedMs: job.endedMs }),
		lines: job.lines,
		bytes: job.bytes,
		...(job.input === undefined ? {} : { input: job.input }),
		outputStamped: job.outputMs !== undefined,
	};
}

function readView(read: JobRead): z.infer<typeof JobReadView> {
	return {
		parts: read.parts.map((part) => ({ stream: part.stream, text: part.text })),
		next: read.next,
		dropped: read.dropped,
		start: read.start,
		end: read.end,
	};
}

////////////////////////////////
//  Group

export const jobs = caseGroup("jobs", {
	shapes: { JobCaps, JobEndView, JobView, JobReadView, JobRefusal, JobStep, JobOutcome },
	kinds: {
		/** One `Jobs` driven by steps, its journal and ends reported after. */
		run: kind(
			z.object({
				caps: JobCaps.exactOptional(),
				/** Its reserve refuses. */
				journalFails: z.boolean().exactOptional(),
				steps: z.array(JobStep).min(1),
			}),
			z.object({
				steps: z.array(JobOutcome),
				journal: z.array(z.string()),
				ended: z.array(z.object({ id: z.string(), end: JobEndView })),
			}),
			async (input, context) => {
				const journal: string[] = [];
				const ended: Array<{ id: string; end: JobEnd }> = [];
				const finished = new Set<string>();
				const waiters = new Map<string, Array<() => void>>();
				let reserved = 0;
				const port: JobJournal = {
					async reserve() {
						if (input.journalFails === true) {
							journal.push("reserve failed");
							throw new Error("the journal refuses");
						}
						reserved += 1;
						const marker = `m${reserved}`;
						journal.push(`reserve ${marker}`);
						return marker;
					},
					async bind(marker) {
						journal.push(`bind ${marker}`);
					},
					async retire(marker) {
						journal.push(`retire ${marker}`);
					},
				};
				const jobs = new Jobs({
					clock: steppedClock(CASE_NOW_MS),
					ids: context.ids,
					...(input.caps === undefined ? {} : { caps: input.caps }),
					markerName: "CASE_MARKER",
					journal: port,
					ended: (job) => {
						if (job.end === undefined) return;
						ended.push({ id: job.id, end: job.end });
						finished.add(job.id);
						for (const wake of waiters.get(job.id) ?? []) wake();
						waiters.delete(job.id);
					},
				});
				const waitFor = (id: string): Promise<void> => {
					if (finished.has(id)) return Promise.resolve();
					return new Promise((resolve) => {
						const held = waiters.get(id);
						if (held === undefined) waiters.set(id, [resolve]);
						else held.push(resolve);
					});
				};
				const steps: Array<z.infer<typeof JobOutcome>> = [];
				for (const step of input.steps) {
					if ("start" in step) {
						const answer = await jobs.start({
							owner: step.start.owner,
							command: step.start.command,
							folder: context.tmp(),
							program: "/bin/sh",
							args: ["-c", step.start.command],
							env: { PATH: process.env["PATH"] ?? "" },
							...(step.start.stdin === undefined ? {} : { stdin: step.start.stdin }),
						});
						steps.push(
							"job" in answer ? { started: view(answer.job) } : { started: { refused: answer.refused } },
						);
					} else if ("wait" in step) {
						await waitFor(step.wait);
						steps.push({ waited: step.wait });
					} else if ("read" in step) {
						const read = jobs.read(step.read, step.cursor, step.max);
						steps.push({ read: read === undefined ? "unknown" : readView(read) });
					} else if ("output" in step) {
						const output = jobs.output(step.output);
						steps.push({ output: output === undefined ? "unknown" : output });
					} else if ("write" in step) {
						const written = jobs.write(step.write, step.text);
						steps.push({ written: written === undefined ? "unknown" : written });
					} else if ("closeInput" in step) {
						jobs.closeInput(step.closeInput);
						steps.push({ closedInput: step.closeInput });
					} else if ("stop" in step) {
						const job = await jobs.stop(step.stop);
						steps.push({ stopped: job === undefined ? "unknown" : view(job) });
					} else if ("stopWhere" in step) {
						const owner = step.stopWhere;
						steps.push({ stopWhere: (await jobs.stopWhere((job) => job.owner === owner)).map(view) });
					} else if ("list" in step) {
						steps.push({ list: jobs.list(step.list).map(view) });
					} else if ("get" in step) {
						const job = jobs.get(step.get);
						steps.push({ get: job === undefined ? "unknown" : view(job) });
					} else {
						await jobs.dispose();
						steps.push({ disposed: true });
					}
				}
				await jobs.dispose();
				return {
					steps,
					journal,
					ended: ended.map((held) => ({ id: held.id, end: held.end })),
				};
			},
			{ context: true },
		),
	},
	sources: casesFor("jobs", jobsCases),
});
