import { chmodSync, mkdirSync } from "node:fs";
import path from "node:path";
import { lineFinder } from "@nyaaai/agentic/files/grep";
import { cursorRows, numberedText, shownSpan } from "@nyaaai/agentic/shell/lines";
import { SHELL_REFUSALS, type ShellPack, shellPack } from "@nyaaai/agentic/shell/pack";
import { z } from "@nyaaai/contract/shape";
import { Reminder } from "@nyaaai/contract/shapes/reminder";
import { ToolDescriptor, ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import { steppedClock } from "@nyaaai/contract/time";
import { diskFolder, type Folder } from "@nyaaai/process/folder";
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
	remindersSeconds: z.int().min(0).exactOptional(),
	minRemindersSeconds: z.int().min(0).exactOptional(),
	reminderJobs: z.int().min(0).exactOptional(),
	reminderChars: z.int().min(1).exactOptional(),
});

const ShellJobCaps = z.object({
	outputBytes: z.int().min(0).exactOptional(),
	ended: z.int().min(0).exactOptional(),
	graceMs: z.int().min(0).exactOptional(),
	shutdownGraceMs: z.int().min(0).exactOptional(),
});

const ShellReminder = z.object({ job: z.string(), reminder: Reminder });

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
		{ name: "tooManyReminders", failure: SHELL_REFUSALS.tooManyReminders(count) },
		{ name: "launchFailed", failure: SHELL_REFUSALS.launchFailed() },
		{ name: "uncontained", failure: SHELL_REFUSALS.uncontained() },
		{ name: "unknownJob", failure: SHELL_REFUSALS.unknownJob(job) },
		{ name: "inputClosed", failure: SHELL_REFUSALS.inputClosed(job) },
	];
}

////////////////////////////////
//  Group

export const shell = caseGroup("shell", {
	shapes: {
		Shell,
		ShellCaps,
		ShellJobCaps,
		ShellReminder,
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

		/** The pack's listings, as a host application shows them. */
		descriptors: kind(
			z.object({}),
			z.object({ descriptors: z.array(ToolDescriptor) }),
			async (_input, context) => {
				const root = context.tmp();
				const jobs = new Jobs({ clock: steppedClock(CASE_NOW_MS), ids: context.ids });
				const folder = await diskFolder(root);
				const pack = shellPack({
					folder: () => folder,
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

		/** `cursorRows`: one window, numbered. */
		lines: kind(
			z.object({
				text: z.string(),
				first: z.int().min(1),
				start: z.int().min(1),
				limit: z.int().min(1),
				pattern: z.string().min(1).exactOptional(),
			}),
			z.object({
				text: z.string(),
				shown: z.object({ from: z.int(), to: z.int() }),
				next: z.int().min(0),
				matches: z.int().min(0).exactOptional(),
				scanIncomplete: z.literal(true).exactOptional(),
			}),
			(input) => {
				const finder = input.pattern === undefined ? undefined : lineFinder(input.pattern);
				if (finder !== undefined && !finder.ok) throw new Error("bad pattern");
				const page = cursorRows(
					input.text,
					input.first,
					input.start,
					input.limit,
					finder?.find,
					finder?.lineCap,
				);
				return {
					text: numberedText(page.rows),
					shown: shownSpan(page.rows, page.start),
					next: page.next,
					...(page.matches === undefined ? {} : { matches: page.matches }),
					...(page.scanIncomplete === true ? { scanIncomplete: true as const } : {}),
				};
			},
		),

		/** Calls over one `Jobs`, with the reminders their ends make. */
		pack: kind(
			z.object({
				tree: z.array(TreeEntry),
				shellCaps: ShellCaps.exactOptional(),
				jobCaps: ShellJobCaps.exactOptional(),
				/** How many `remind` calls fail first. */
				refusedReminders: z.int().min(0).exactOptional(),
				/** A caller's root under the case's. */
				folders: z.record(z.string(), z.string()).exactOptional(),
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
				let refusing = input.refusedReminders ?? 0;
				let pack: ShellPack<string> | undefined;
				const jobs = new Jobs({
					clock: steppedClock(CASE_NOW_MS),
					ids: context.ids,
					...(input.jobCaps === undefined ? {} : { caps: input.jobCaps }),
					ended: (job) => pack?.ended(job),
				});
				const env = { PATH: process.env["PATH"] ?? "" };
				const whole = await diskFolder(root);
				const folders = new Map<string, Folder>();
				for (const [caller, sub] of Object.entries(input.folders ?? {})) {
					const at = path.join(root, sub);
					mkdirSync(at, { recursive: true });
					folders.set(caller, await diskFolder(at));
				}
				pack = shellPack({
					folder: (caller) => folders.get(caller) ?? whole,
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
					remind: (job, reminder) => {
						if (refusing > 0) {
							refusing -= 1;
							throw new Error("refused");
						}
						reminders.push({ job: job.id, reminder });
					},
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
