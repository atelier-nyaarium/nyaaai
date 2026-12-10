import { chmodSync } from "node:fs";
import path from "node:path";
import { lineFinder } from "@nyaaai/agentic/files/grep";
import { linesOf } from "@nyaaai/agentic/files/text";
import { fittedRows, numberedText, pickedRows, shownSpan } from "@nyaaai/agentic/shell/lines";
import { jobEnded, SHELL_REFUSALS, type ShellPack, shellPack } from "@nyaaai/agentic/shell/pack";
import { z } from "@nyaaai/contract/shape";
import { Reminder } from "@nyaaai/contract/shapes/reminder";
import { ToolDescriptor, ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import { steppedClock } from "@nyaaai/contract/time";
import { diskFolder } from "@nyaaai/process/folder";
import type { Job, JobEnd } from "@nyaaai/process/jobs";
import { Jobs } from "@nyaaai/process/jobs";
import { findShell, shellLine } from "@nyaaai/process/shell";
import { CASE_NOW_MS, TMP_MARK } from "@nyaaai/testkit/caseContext";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { plant, TreeEntry } from "@nyaaai/testkit/tree";
import { shellCases } from "../caseSources/shell";
import { mountedPack, packDescriptors } from "./toolHost";

////////////////////////////////
//  Shapes

const Shell = z.object({ name: z.string(), program: z.string(), args: z.array(z.string()) });

const ShellCaps = z.object({
	waitSeconds: z.int().min(0).exactOptional(),
	maxWaitSeconds: z.int().min(0).exactOptional(),
	writeWaitSeconds: z.int().min(0).exactOptional(),
	lines: z.int().min(1).exactOptional(),
});

const ShellJobCaps = z.object({
	outputBytes: z.int().min(0).exactOptional(),
	running: z.int().min(0).exactOptional(),
	ended: z.int().min(0).exactOptional(),
	graceMs: z.int().min(0).exactOptional(),
});

const ShellJobEnd = z.union([
	z.object({ how: z.literal("exited"), code: z.int().nullable() }),
	z.object({ how: z.literal("signaled"), signal: z.int() }),
	z.object({ how: z.literal("stopped") }),
	z.object({ how: z.literal("lost") }),
]);

const ShellReminder = z.object({ job: z.string(), reminder: Reminder });

const ShellJob = z.object({
	id: z.string(),
	command: z.string(),
	startedMs: z.int(),
	endedMs: z.int(),
	lines: z.int().min(0),
	end: ShellJobEnd,
});

const LineRow = z.object({ number: z.int(), text: z.string() });

const ShellLineQuery = z.object({
	offset: z.int().min(1).exactOptional(),
	limit: z.int().min(1),
	pattern: z.string().min(1).exactOptional(),
	mode: z.enum(["text", "regex"]).exactOptional(),
	room: z.int().min(0).exactOptional(),
});

const ShellLinePage = z.object({
	rows: z.array(LineRow),
	shown: z.object({ from: z.int(), to: z.int() }),
	matches: z.int().min(0).exactOptional(),
	scanIncomplete: z.literal(true).exactOptional(),
});

const ShellRefusalSlots = z.object({ job: z.string(), count: z.int().min(0) });

/** Plants before the call. */
const ShellCall = z.object({
	tool: z.string(),
	input: z.unknown(),
	/** Names its owner. Default `case`. */
	caller: z.string().exactOptional(),
	room: z.int().min(0).exactOptional(),
	plant: z.array(TreeEntry).exactOptional(),
	cancelAfterMs: z.int().min(0).exactOptional(),
});

////////////////////////////////
//  Functions & Helpers

/** Every refusal of the pack, in its order. */
function refusalsOf(slots: z.infer<typeof ShellRefusalSlots>): Array<{ name: string; failure: ToolFailure }> {
	const { job, count } = slots;
	return [
		{ name: "tooManyJobs", failure: SHELL_REFUSALS.tooManyJobs(count) },
		{ name: "launchFailed", failure: SHELL_REFUSALS.launchFailed() },
		{ name: "uncontained", failure: SHELL_REFUSALS.uncontained() },
		{ name: "unknownJob", failure: SHELL_REFUSALS.unknownJob(job) },
		{ name: "noInput", failure: SHELL_REFUSALS.noInput(job) },
		{ name: "inputClosed", failure: SHELL_REFUSALS.inputClosed(job) },
	];
}

const endedOf = (end: z.infer<typeof ShellJobEnd>): JobEnd =>
	end.how === "exited"
		? { how: "exited", code: end.code }
		: end.how === "signaled"
			? { how: "signaled", signal: end.signal }
			: { how: end.how };

/** A job for its reminder alone. */
function reminderOf(job: z.infer<typeof ShellJob>): Reminder {
	const held: Job = {
		id: job.id,
		owner: "",
		command: job.command,
		folder: "",
		pid: 0,
		startedMs: job.startedMs,
		marker: "",
		state: "ended",
		end: endedOf(job.end),
		endedMs: job.endedMs,
		lines: job.lines,
		bytes: 0,
	};
	return jobEnded(held);
}

/** Numbered text, as the pack measures it. */
const numberedLength = (rows: readonly { number: number; text: string }[]): number => numberedText(rows).length;

////////////////////////////////
//  Group

export const shell = caseGroup("shell", {
	shapes: {
		Shell,
		ShellCaps,
		ShellJobCaps,
		ShellJobEnd,
		ShellReminder,
		ShellJob,
		LineRow,
		ShellLineQuery,
		ShellLinePage,
		ShellCall,
	},
	kinds: {
		line: kind(
			z.object({ program: z.string(), args: z.array(z.string()), cwd: z.string().exactOptional() }),
			z.object({ line: z.string() }),
			({ program, args, cwd }) => ({ line: shellLine(program, args, cwd) }),
		),

		/** A planted folder, its `bash` executable or not. */
		find: kind(
			z.object({ path: z.string(), executable: z.boolean() }),
			z.object({ shell: Shell }),
			async (input, context) => {
				const tmp = context.tmp();
				const file = path.join(tmp, "bin", "bash");
				plant(tmp, [{ path: "bin/bash", text: "" }]);
				chmodSync(file, input.executable ? 0o755 : 0o644);
				const shell = await findShell({ PATH: input.path.replaceAll(TMP_MARK, tmp) });
				return { shell: { ...shell, args: [...shell.args] } };
			},
			{ context: true },
		),

		/** The pack's listings, as a host shows them. */
		descriptors: kind(
			z.object({}),
			z.object({ descriptors: z.array(ToolDescriptor) }),
			async (_input, context) => {
				const root = context.tmp();
				const jobs = new Jobs({ clock: steppedClock(CASE_NOW_MS), ids: context.ids });
				const pack = shellPack({
					folder: await diskFolder(root),
					jobs,
					owner: () => ({ owner: "case" }),
					env: () => ({ PATH: "" }),
					shell: { name: "sh", program: "/bin/sh", args: ["-c"] },
				});
				try {
					return { descriptors: packDescriptors("shell", pack.tools) };
				} finally {
					await jobs.dispose();
				}
			},
			{ context: true },
		),

		/** Every refusal, from the same slots. */
		refusals: kind(
			ShellRefusalSlots,
			z.object({ refusals: z.array(z.object({ name: z.string(), failure: ToolFailure })) }),
			(input) => ({ refusals: refusalsOf(input) }),
		),

		/** The reminder each end kind makes. */
		jobEnded: kind(z.object({ jobs: z.array(ShellJob) }), z.object({ reminders: z.array(Reminder) }), (input) => ({
			reminders: input.jobs.map(reminderOf),
		})),

		/** `pickedRows`, then `fittedRows` on the numbered text. */
		lines: kind(
			z.object({
				text: z.string(),
				first: z.int().min(1),
				queries: z.array(ShellLineQuery),
			}),
			z.object({ pages: z.array(ShellLinePage) }),
			(input) => {
				const all = linesOf(input.text).length;
				const pages = input.queries.map((query) => {
					const finder =
						query.pattern === undefined ? undefined : lineFinder(query.pattern, query.mode ?? "text");
					if (finder !== undefined && !finder.ok) throw new Error("bad pattern");
					const page = pickedRows(input.text, input.first, {
						...(query.offset === undefined ? {} : { offset: query.offset }),
						limit: query.limit,
						...(finder === undefined ? {} : { find: finder.find }),
						...(finder?.lineCap === undefined ? {} : { findCap: finder.lineCap }),
					});
					const fits = (rows: readonly { number: number; text: string }[]): boolean =>
						query.room === undefined || numberedLength(rows) <= query.room;
					const rows = fittedRows(page.rows, query.offset !== undefined, fits);
					return {
						rows,
						shown: shownSpan(rows, query.offset ?? input.first + all),
						...(page.matches === undefined ? {} : { matches: page.matches }),
						...(page.scanIncomplete === true ? { scanIncomplete: true as const } : {}),
					};
				});
				return { pages };
			},
		),

		/** Calls over one root, with the reminders their ends make. */
		pack: kind(
			z.object({
				tree: z.array(TreeEntry),
				shellCaps: ShellCaps.exactOptional(),
				jobCaps: ShellJobCaps.exactOptional(),
				calls: z.array(ShellCall),
			}),
			z.object({
				answers: z.array(ToolOutcome),
				reminders: z.array(ShellReminder),
				tree: z.array(TreeEntry),
			}),
			async (input, context) => {
				const root = context.tmp();
				const reminders: Array<z.infer<typeof ShellReminder>> = [];
				let pack: ShellPack<string> | undefined;
				const jobs = new Jobs({
					clock: steppedClock(CASE_NOW_MS),
					ids: context.ids,
					...(input.jobCaps === undefined ? {} : { caps: input.jobCaps }),
					ended: (job) => pack?.ended(job),
				});
				const env = { PATH: process.env["PATH"] ?? "" };
				pack = shellPack({
					folder: await diskFolder(root),
					jobs,
					owner: (caller) => ({ owner: caller }),
					env: () => env,
					shell: { name: "sh", program: "/bin/sh", args: ["-c"] },
					scheduler: {
						nowMs: () => CASE_NOW_MS,
						schedule: (ms, run) => {
							const timer = setTimeout(run, ms);
							return () => clearTimeout(timer);
						},
					},
					...(input.shellCaps === undefined ? {} : { caps: input.shellCaps }),
					remind: (job, reminder) => reminders.push({ job: job.id, reminder }),
				});
				const played = await mountedPack({
					folder: root,
					tree: input.tree,
					source: "shell",
					tools: async () => pack?.tools ?? [],
					settled: () => {},
					calls: input.calls,
				});
				await jobs.dispose();
				return { answers: played.answers, reminders, tree: played.tree };
			},
			{ context: true },
		),
	},
	sources: casesFor("shell", shellCases),
});
