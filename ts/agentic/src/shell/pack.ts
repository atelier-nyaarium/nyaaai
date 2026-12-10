// Commands and background jobs over one root.

import { numberText } from "@nyaaai/contract/number";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { Reminder } from "@nyaaai/contract/shapes/reminder";
import {
	type CommandEnd,
	type ListedJob,
	ListJobsInput,
	ListJobsOutput,
	ReadJobInput,
	ReadJobOutput,
	RunCommandInput,
	RunCommandOutput,
	StartJobInput,
	StartJobOutput,
	StopJobInput,
	StopJobOutput,
} from "@nyaaai/contract/shapes/shell";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { cutUtf8, textLength, utf8Length } from "@nyaaai/contract/text";
import { type Scheduler, systemScheduler } from "@nyaaai/contract/time";
import { diskFolder, type Folder } from "@nyaaai/process/folder";
import type { Job, JobEnd, JobOwner, JobRead, Jobs } from "@nyaaai/process/jobs";
import type { Shell } from "@nyaaai/process/shell";
import { type Exit, launch, stop } from "@nyaaai/process/spawn";
import { Spool, textOf } from "@nyaaai/process/spool";
import {
	shellEndExited,
	shellEndLost,
	shellEndSignaled,
	shellEndStopped,
	shellJobEnded,
	shellLaunchFailed,
	shellLaunchFailedFix,
	shellListJobs,
	shellReadJob,
	shellRunCommand,
	shellStartJob,
	shellStopJob,
	shellTooManyJobs,
	shellTooManyJobsFix,
	shellUncontained,
	shellUncontainedFix,
	shellUnknownJob,
	shellUnknownJobFix,
} from "../prompts";
import { declared } from "../tools/declare";
import { PATH_REFUSALS, unresolvedRefusal } from "../tools/paths";
import { rendered } from "../tools/render";
import type { Declared, Invocation, Ran, Tool } from "../tools/tool";

////////////////////////////////
//  Interfaces & Types

/** Missing caps use defaults. */
export interface ShellCaps {
	/** Output a command keeps. */
	outputBytes?: number;
	timeoutSeconds?: number;
	maxTimeoutSeconds?: number;
	/** Between `term` and `kill`. */
	graceMs?: number;
}

/** What a command changed among the tracked files. */
export type DriftSeen = { changed: readonly string[] } | { unread: true };

/** `C` is host context. */
export interface ShellPorts<C> {
	/** Absolute. */
	root: string;
	jobs: Jobs;
	owner(context: C): JobOwner;
	/** A command's whole environment. */
	env(context: C): Readonly<Record<string, string>>;
	shell: Shell;
	/** Runs a command's deadline. */
	scheduler?: Pick<Scheduler, "schedule">;
	caps?: ShellCaps;
	/** Called before a command; its answer after. */
	drift?(context: C): Promise<() => Promise<DriftSeen>>;
}

type Placed = { ok: true; folder: string; cwd: string } | { ok: false; error: ToolFailure };

type EndFields = { end: JobEnd["how"]; code?: number; signal?: number };

////////////////////////////////
//  Constants

export const SHELL_CAPS: Required<ShellCaps> = {
	outputBytes: 1024 * 1024,
	timeoutSeconds: 120,
	maxTimeoutSeconds: 600,
	graceMs: 5_000,
};

const FIELD_TEXTS = {
	command: "Command line.",
	cwd: "Folder to run in. Default: the root.",
	timeout: "Seconds before it is stopped.",
	job: "Job id from `start_job`.",
	cursor: "Byte offset. Default 0.",
} as const;

const RUNS_ALONE = {} as const;

const CONCURRENT = { concurrent: true } as const;

////////////////////////////////
//  Functions & Helpers

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

/** Refusals of the shell pack. */
export const SHELL_REFUSALS = {
	tooManyJobs: (count: number) =>
		failure("tooManyJobs", shellTooManyJobs({ count: numberText(count) }), shellTooManyJobsFix),
	launchFailed: () => failure("launchFailed", shellLaunchFailed, shellLaunchFailedFix),
	uncontained: () => failure("uncontained", shellUncontained, shellUncontainedFix),
	unknownJob: (job: string) => failure("unknownJob", shellUnknownJob({ job }), shellUnknownJobFix),
} as const;

/** Listings for `shell`, with the caps' timeouts. */
export function shellDescriptors(shell: string, caps: ShellCaps = {}) {
	const timeout = numberText(caps.timeoutSeconds ?? SHELL_CAPS.timeoutSeconds);
	const maxTimeout = numberText(caps.maxTimeoutSeconds ?? SHELL_CAPS.maxTimeoutSeconds);
	return {
		run_command: declared(
			"run_command",
			shellRunCommand({ shell, timeout, maxTimeout }),
			RunCommandInput,
			RunCommandOutput,
			FIELD_TEXTS,
			RUNS_ALONE,
		),
		start_job: declared(
			"start_job",
			shellStartJob({ shell }),
			StartJobInput,
			StartJobOutput,
			FIELD_TEXTS,
			RUNS_ALONE,
		),
		read_job: declared("read_job", shellReadJob, ReadJobInput, ReadJobOutput, FIELD_TEXTS, CONCURRENT),
		stop_job: declared("stop_job", shellStopJob, StopJobInput, StopJobOutput, FIELD_TEXTS, RUNS_ALONE),
		list_jobs: declared("list_jobs", shellListJobs, ListJobsInput, ListJobsOutput, FIELD_TEXTS, CONCURRENT),
	};
}

/** The listings with fixed slots, for generated Rust. */
export const SHELL_DESCRIPTORS = shellDescriptors("sh");

function endFields(end: JobEnd): EndFields {
	if (end.how === "exited") return end.code === null ? { end: "exited" } : { end: "exited", code: end.code };
	if (end.how === "signaled") return { end: "signaled", signal: end.signal };
	return { end: end.how };
}

/** The last characters of `text` within `maxBytes` of UTF-8. */
function tailUtf8(text: string, maxBytes: number): string {
	const chars = [...text];
	let bytes = 0;
	let from = chars.length;
	while (from > 0) {
		const size = utf8Length(chars[from - 1] as string);
		if (bytes + size > maxBytes) break;
		bytes += size;
		from -= 1;
	}
	return chars.slice(from).join("");
}

/**
 * The whole output when it fits, else the largest equal head and tail that do.
 * Output the cap dropped leaves no head: only a tail.
 */
function fittedOutput(
	text: string,
	dropped: number,
	fits: (cut: { output: string; omitted?: number; tail?: string }) => boolean,
): { output: string; omitted?: number; tail?: string } {
	if (dropped === 0 && fits({ output: text })) return { output: text };
	const total = utf8Length(text);
	const cutAt = (bytes: number) => {
		const head = dropped === 0 ? cutUtf8(text, bytes) : "";
		const tail = tailUtf8(text, bytes);
		return { output: head, omitted: dropped + total - utf8Length(head) - utf8Length(tail), tail };
	};
	// Low fits; high fails.
	let low = 0;
	let high = (dropped === 0 ? Math.floor(total / 2) : total) + 1;
	while (high - low > 1) {
		const middle = low + Math.floor((high - low) / 2);
		if (fits(cutAt(middle))) low = middle;
		else high = middle;
	}
	return cutAt(low);
}

/** What a run's exit, or its stop, answers. */
function commandEnd(exit: Exclude<Exit, { unstarted: string }>, why: CommandEnd | undefined) {
	if (why !== undefined) return { end: why };
	if (exit.signal !== null) return { end: "signaled" as const, signal: exit.signal };
	return exit.code === null ? { end: "exited" as const } : { end: "exited" as const, code: exit.code };
}

/** What a drift port saw, as answer fields. */
function driftFields(seen: DriftSeen | undefined): { changed?: string[]; status?: "unread" } {
	if (seen === undefined) return {};
	if ("unread" in seen) return { status: "unread" };
	return seen.changed.length === 0 ? {} : { changed: [...seen.changed] };
}

const fitsRoom = (room: number | undefined, value: Json): boolean =>
	room === undefined || textLength(rendered({ status: "ok", value }).text) <= room;

////////////////////////////////
//  Functions

/** The reminder a consumer posts when a job ends. */
export function jobEnded(job: Job): Reminder {
	const end = job.end ?? { how: "lost" };
	let said: string;
	if (end.how === "exited") said = shellEndExited({ code: end.code === null ? "?" : numberText(end.code) });
	else if (end.how === "signaled") said = shellEndSignaled({ signal: numberText(end.signal) });
	else if (end.how === "stopped") said = shellEndStopped;
	else said = shellEndLost;
	return { lines: [shellJobEnded({ job: job.id, end: said, command: job.command })] };
}

export function shellPack<C>(ports: ShellPorts<C>): Tool<C>[] {
	const { root, jobs, shell } = ports;
	const caps = { ...SHELL_CAPS, ...ports.caps };
	const scheduler = ports.scheduler ?? systemScheduler;
	let disk: Promise<Folder> | undefined;
	/** A folder in the root starts with it. */
	const under = root.endsWith("/") ? root : `${root}/`;
	const descriptors = shellDescriptors(shell.name, caps);
	const tool = (descriptor: Declared, run: Tool<C>["run"]): Tool<C> => ({ descriptor, run });

	/** `cwd` as a real folder in the root. */
	const placed = async (raw: string | undefined): Promise<Placed> => {
		const asked = raw ?? ".";
		disk ??= diskFolder(root);
		const folder = await disk;
		const held = await folder.resolve(asked);
		if (!held.ok) return { ok: false, error: unresolvedRefusal(asked, held.why) };
		const probe = await folder.list(held.path, 0);
		if (!probe.ok) {
			if (probe.why === "notFolder" || probe.why === "notFile")
				return { ok: false, error: PATH_REFUSALS.notFolder(asked) };
			if (probe.why === "failed") return { ok: false, error: PATH_REFUSALS.ioFailed(asked, probe.code) };
			return { ok: false, error: PATH_REFUSALS.missing(asked) };
		}
		return { ok: true, folder: held.path === "." ? root : `${under}${held.path}`, cwd: held.path };
	};
	/** A job this caller owns. */
	const owned = (id: string, call: Invocation<C>): Job | undefined => {
		const job = jobs.get(id);
		return job === undefined || job.owner !== ports.owner(call.context).owner ? undefined : job;
	};
	const cwdOf = (job: Job): string => (job.folder === root ? "." : job.folder.slice(under.length));

	return [
		tool(descriptors.run_command, async (input, call): Promise<Ran> => {
			const { command, cwd, timeout } = input as RunCommandInput;
			const place = await placed(cwd);
			if (!place.ok) return place;
			const after = await ports.drift?.(call.context).catch(() => undefined);
			const spool = new Spool(caps.outputBytes);
			const child = launch({
				program: shell.program,
				args: [...shell.args, command],
				cwd: place.folder,
				env: ports.env(call.context),
				stdin: "none",
				lifeline: true,
				sink: spool,
			});
			let why: CommandEnd | undefined;
			const end = (reason: CommandEnd) => {
				if (why !== undefined) return;
				why = reason;
				void stop(child, caps.graceMs);
			};
			const seconds = Math.min(timeout ?? caps.timeoutSeconds, caps.maxTimeoutSeconds);
			const cancelTimer = scheduler.schedule(seconds * 1000, () => end("timedOut"));
			const onAbort = () => end("cancelled");
			call.signal.addEventListener("abort", onAbort, { once: true });
			if (call.signal.aborted) onAbort();
			let exit: Exit;
			try {
				exit = await child.exited;
			} finally {
				cancelTimer();
				call.signal.removeEventListener("abort", onAbort);
			}
			if ("unstarted" in exit)
				return {
					ok: false,
					error: exit.unstarted === "failed" ? SHELL_REFUSALS.launchFailed() : SHELL_REFUSALS.uncontained(),
				};
			let seen: DriftSeen | undefined;
			if (ports.drift !== undefined)
				seen = after === undefined ? { unread: true } : await after().catch(() => ({ unread: true as const }));
			const ended = commandEnd(exit, why);
			const drift = driftFields(seen);
			const read = spool.read(spool.start, Number.MAX_SAFE_INTEGER);
			const cut = fittedOutput(textOf(read), spool.start, (each) =>
				fitsRoom(call.room, { ...ended, ...each, ...drift }),
			);
			return { ok: true, value: { ...ended, ...cut, ...drift } };
		}),

		tool(descriptors.start_job, async (input, call): Promise<Ran> => {
			const { command, cwd } = input as StartJobInput;
			const place = await placed(cwd);
			if (!place.ok) return place;
			const who = ports.owner(call.context);
			const started = await jobs.start({
				...who,
				command,
				folder: place.folder,
				program: shell.program,
				args: [...shell.args, command],
				env: ports.env(call.context),
			});
			if (!("refused" in started)) return { ok: true, value: { job: started.job.id } };
			if (started.refused === "tooMany") {
				const running = jobs.list(who.owner).filter((job) => job.state !== "ended").length;
				return { ok: false, error: SHELL_REFUSALS.tooManyJobs(running) };
			}
			if (started.refused === "uncontained") return { ok: false, error: SHELL_REFUSALS.uncontained() };
			return { ok: false, error: SHELL_REFUSALS.launchFailed() };
		}),

		tool(descriptors.read_job, async (input, call): Promise<Ran> => {
			const { job: id, cursor = 0 } = input as ReadJobInput;
			const job = owned(id, call);
			if (job === undefined) return { ok: false, error: SHELL_REFUSALS.unknownJob(id) };
			// One state for every page tried.
			const now = jobs.get(id) ?? job;
			const answerAt = (read: JobRead): Json => ({
				state: now.state,
				...(now.end === undefined ? {} : endFields(now.end)),
				output: textOf(read),
				next: read.next,
				...(read.dropped > 0 ? { dropped: read.dropped } : {}),
				...(read.next < read.end ? { more: true } : {}),
			});
			const whole = jobs.read(id, cursor, Number.MAX_SAFE_INTEGER);
			if (whole === undefined) return { ok: false, error: SHELL_REFUSALS.unknownJob(id) };
			if (fitsRoom(call.room, answerAt(whole))) return { ok: true, value: answerAt(whole) };
			// Low fits; high fails.
			let low = 1;
			let high = whole.next - Math.max(cursor, whole.start);
			let best = jobs.read(id, cursor, low) ?? whole;
			while (high - low > 1) {
				const middle = low + Math.floor((high - low) / 2);
				const read = jobs.read(id, cursor, middle);
				if (read !== undefined && fitsRoom(call.room, answerAt(read))) {
					low = middle;
					best = read;
				} else high = middle;
			}
			return { ok: true, value: answerAt(best) };
		}),

		tool(descriptors.stop_job, async (input, call): Promise<Ran> => {
			const { job: id } = input as StopJobInput;
			if (owned(id, call) === undefined) return { ok: false, error: SHELL_REFUSALS.unknownJob(id) };
			const stopped = await jobs.stop(id);
			if (stopped?.end === undefined) return { ok: false, error: SHELL_REFUSALS.unknownJob(id) };
			return { ok: true, value: endFields(stopped.end) };
		}),

		tool(descriptors.list_jobs, async (_input, call): Promise<Ran> => {
			const listed: ListedJob[] = jobs.list(ports.owner(call.context).owner).map((job) => ({
				job: job.id,
				command: job.command,
				cwd: cwdOf(job),
				state: job.state,
				...(job.end === undefined ? {} : endFields(job.end)),
			}));
			return { ok: true, value: { jobs: listed } };
		}),
	];
}
