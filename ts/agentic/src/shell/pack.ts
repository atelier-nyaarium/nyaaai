// Commands as jobs over one root.

import { numberText } from "@nyaaai/contract/number";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { Reminder } from "@nyaaai/contract/shapes/reminder";
import {
	JobStatus,
	type ListedJob,
	ListJobsInput,
	ListJobsOutput,
	ReadJobInput,
	ReadJobOutput,
	RunCommandInput,
	RunCommandOutput,
	StopJobInput,
	WriteJobInput,
	WriteJobOutput,
} from "@nyaaai/contract/shapes/shell";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { textLength } from "@nyaaai/contract/text";
import { type Scheduler, systemScheduler } from "@nyaaai/contract/time";
import type { Folder } from "@nyaaai/process/folder";
import type { Job, JobEnd, JobOutput, JobOwner, Jobs } from "@nyaaai/process/jobs";
import type { Shell } from "@nyaaai/process/shell";
import { lineFinder } from "../files/grep";
import { raced } from "../models/view";
import {
	shellEndExited,
	shellEndLost,
	shellEndSignaled,
	shellEndStopped,
	shellInputClosed,
	shellInputClosedFix,
	shellJobEnded,
	shellJobOutput,
	shellLaunchFailed,
	shellLaunchFailedFix,
	shellListJobs,
	shellNoInput,
	shellNoInputFix,
	shellReadJob,
	shellRunCommand,
	shellStopJob,
	shellTooManyJobs,
	shellTooManyJobsFix,
	shellUncontained,
	shellUncontainedFix,
	shellUnknownJob,
	shellUnknownJobFix,
	shellWriteJob,
} from "../prompts";
import { declared } from "../tools/declare";
import { PATH_REFUSALS, unresolvedRefusal } from "../tools/paths";
import { rendered } from "../tools/render";
import type { Declared, Invocation, Ran, Tool } from "../tools/tool";
import { fittedRows, numberedText, pickedRows, plainText, type Row, shownSpan } from "./lines";

////////////////////////////////
//  Interfaces & Types

/** Missing caps use defaults. */
export interface ShellCaps {
	/** `wait` of `run_command` when not given. */
	waitSeconds?: number;
	/** Longest `wait`. */
	maxWaitSeconds?: number;
	/** `wait` of `write_job` when not given. */
	writeWaitSeconds?: number;
	/** `limit` when not given. */
	lines?: number;
}

/** What a command changed among the tracked files. */
export type DriftSeen = { changed: readonly string[] } | { unread: true };

/** `C` is host context. */
export interface ShellPorts<C> {
	folder: Folder;
	jobs: Jobs;
	/** Its `owner` alone decides whose job is whose. */
	owner(context: C): JobOwner;
	/** A command's whole environment. */
	env(context: C): Readonly<Record<string, string>>;
	shell: Shell;
	/** Runs the waits. Reads the times a status tells. */
	scheduler?: Pick<Scheduler, "schedule" | "nowMs">;
	caps?: ShellCaps;
	/** Called before a command; its answer after. */
	drift?(context: C): Promise<() => Promise<DriftSeen>>;
	/** Posts the reminder of an end no call answered. */
	remind?(job: Job, reminder: Reminder): void;
}

export interface ShellPack<C> {
	tools: Tool<C>[];
	/** For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`. */
	ended(job: Job): void;
}

type Placed = { ok: true; folder: string } | { ok: false; error: ToolFailure };

type Drift = { changed?: string[]; status?: "unread" };

////////////////////////////////
//  Constants

export const SHELL_CAPS: Required<ShellCaps> = {
	waitSeconds: 30,
	maxWaitSeconds: 600,
	writeWaitSeconds: 2,
	lines: 2000,
};

/** The same for every caps, so generated Rust can hold them. */
const FIELD_TEXTS = {
	command: "Command line.",
	cwd: "Folder to run in. Default: the root.",
	wait: "Seconds to wait for its end.",
	interactive: "Keeps stdin open for `write_job`.",
	job: "Job id.",
	offset: "First line, from 1.",
	limit: "Line count.",
	pattern: 'Case-sensitive substring, or a `/pattern/flags` regex with `mode: "regex"`.',
	mode: "How `pattern` reads. Default `text`.",
	text: "Text to send.",
	end: "Ends its input.",
} as const;

const RUNS_ALONE = {} as const;

const CONCURRENT = { concurrent: true } as const;

////////////////////////////////
//  Functions & Helpers

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

/** Each cap, or its default. */
const cappedBy = (caps: ShellCaps = {}): Required<ShellCaps> => ({
	waitSeconds: caps.waitSeconds ?? SHELL_CAPS.waitSeconds,
	maxWaitSeconds: caps.maxWaitSeconds ?? SHELL_CAPS.maxWaitSeconds,
	writeWaitSeconds: caps.writeWaitSeconds ?? SHELL_CAPS.writeWaitSeconds,
	lines: caps.lines ?? SHELL_CAPS.lines,
});

/** Refusals of the shell pack. */
export const SHELL_REFUSALS = {
	tooManyJobs: (count: number) =>
		failure("tooManyJobs", shellTooManyJobs({ count: numberText(count) }), shellTooManyJobsFix),
	launchFailed: () => failure("launchFailed", shellLaunchFailed, shellLaunchFailedFix),
	uncontained: () => failure("uncontained", shellUncontained, shellUncontainedFix),
	unknownJob: (job: string) => failure("unknownJob", shellUnknownJob({ job }), shellUnknownJobFix),
	noInput: (job: string) => failure("noInput", shellNoInput({ job }), shellNoInputFix),
	inputClosed: (job: string) => failure("inputClosed", shellInputClosed({ job }), shellInputClosedFix),
} as const;

/** Listings for `shell`, with the caps' waits and line count. */
export function shellDescriptors(shell: string, caps?: ShellCaps) {
	const resolved = cappedBy(caps);
	const wait = numberText(resolved.waitSeconds);
	const maxWait = numberText(resolved.maxWaitSeconds);
	const writeWait = numberText(resolved.writeWaitSeconds);
	const lines = numberText(resolved.lines);
	return {
		run_command: declared(
			"run_command",
			shellRunCommand({ shell, wait, maxWait, writeWait }),
			RunCommandInput,
			RunCommandOutput,
			FIELD_TEXTS,
			RUNS_ALONE,
		),
		read_job: declared(
			"read_job",
			shellReadJob({ lines, maxWait }),
			ReadJobInput,
			ReadJobOutput,
			FIELD_TEXTS,
			CONCURRENT,
		),
		write_job: declared(
			"write_job",
			shellWriteJob({ wait: writeWait, maxWait }),
			WriteJobInput,
			WriteJobOutput,
			FIELD_TEXTS,
			RUNS_ALONE,
		),
		stop_job: declared("stop_job", shellStopJob, StopJobInput, JobStatus, FIELD_TEXTS, RUNS_ALONE),
		list_jobs: declared("list_jobs", shellListJobs, ListJobsInput, ListJobsOutput, FIELD_TEXTS, CONCURRENT),
	};
}

/** The listings with fixed slots, for generated Rust. */
export const SHELL_DESCRIPTORS = shellDescriptors("sh");

function endFields(end: JobEnd): { end: JobEnd["how"]; code?: number; signal?: number } {
	if (end.how === "exited") return end.code === null ? { end: "exited" } : { end: "exited", code: end.code };
	if (end.how === "signaled") return { end: "signaled", signal: end.signal };
	return { end: end.how };
}

const wholeSeconds = (ms: number): number => Math.max(0, Math.floor(ms / 1000));

/** `size` is an output read at the same moment. */
function statusOf(job: Job, nowMs: number, size: { lines: number; bytes: number } = job): JobStatus {
	return {
		job: job.id,
		state: job.state,
		...(job.end === undefined ? {} : endFields(job.end)),
		seconds: wholeSeconds((job.endedMs ?? nowMs) - job.startedMs),
		...(job.state === "ended" ? {} : { quiet: wholeSeconds(nowMs - (job.outputMs ?? job.startedMs)) }),
		lines: size.lines,
		bytes: size.bytes,
	};
}

/** What a drift port saw, as answer fields. */
function driftFields(seen: DriftSeen | undefined): Drift {
	if (seen === undefined) return {};
	if ("unread" in seen) return { status: "unread" };
	return seen.changed.length === 0 ? {} : { changed: [...seen.changed] };
}

const fitsRoom = (room: number | undefined, value: Json): boolean =>
	room === undefined || textLength(rendered({ status: "ok", value }).text) <= room;

/** The line the output's new text starts in. */
const nextLine = (output: JobOutput): number =>
	output.text === "" || output.text.endsWith("\n") ? output.lines + 1 : Math.max(1, output.lines);

////////////////////////////////
//  Functions

/** The reminder of a job's end. */
export function jobEnded(job: Job): Reminder {
	const end = job.end ?? { how: "lost" };
	let said: string;
	if (end.how === "exited") said = shellEndExited({ code: end.code === null ? "?" : numberText(end.code) });
	else if (end.how === "signaled") said = shellEndSignaled({ signal: numberText(end.signal) });
	else if (end.how === "stopped") said = shellEndStopped;
	else said = shellEndLost;
	const seconds = numberText(wholeSeconds((job.endedMs ?? job.startedMs) - job.startedMs));
	return {
		next: "read_job",
		lines: [
			shellJobEnded({ job: job.id, end: said, seconds, command: job.command }),
			shellJobOutput({ lines: numberText(job.lines) }),
		],
	};
}

export function shellPack<C>(ports: ShellPorts<C>): ShellPack<C> {
	const { folder, jobs, shell } = ports;
	const root = folder.root;
	const caps = cappedBy(ports.caps);
	const scheduler = ports.scheduler ?? systemScheduler;
	/** A folder in the root starts with it. */
	const under = root.endsWith("/") ? root : `${root}/`;
	const descriptors = shellDescriptors(shell.name, caps);
	const tool = (descriptor: Declared, run: Tool<C>["run"]): Tool<C> => ({ descriptor, run });
	/** Calls waiting on each job, woken at its end. */
	const waiters = new Map<string, Set<() => void>>();
	/** Ended jobs whose end a waiting call is to answer. */
	const held = new Set<string>();

	/** `cwd` as a real folder in the root. */
	const placed = async (raw: string | undefined): Promise<Placed> => {
		const asked = raw ?? ".";
		const held = await folder.resolve(asked);
		if (!held.ok) return { ok: false, error: unresolvedRefusal(asked, held.why) };
		const probe = await folder.list(held.path, 0);
		if (!probe.ok) {
			if (probe.why === "notFolder" || probe.why === "notFile")
				return { ok: false, error: PATH_REFUSALS.notFolder(asked) };
			if (probe.why === "failed") return { ok: false, error: PATH_REFUSALS.ioFailed(asked, probe.code) };
			return { ok: false, error: PATH_REFUSALS.missing(asked) };
		}
		return { ok: true, folder: held.path === "." ? root : `${under}${held.path}` };
	};
	/** A job this caller owns. */
	const owned = (id: string, call: Invocation<C>): Job | undefined => {
		const job = jobs.get(id);
		return job === undefined || job.owner !== ports.owner(call.context).owner ? undefined : job;
	};
	/** Another root's job keeps its folder. */
	const cwdOf = (job: Job): string => {
		if (job.folder === root) return ".";
		return job.folder.startsWith(under) ? job.folder.slice(under.length) : job.folder;
	};
	const unknown = (id: string): Ran => ({ ok: false, error: SHELL_REFUSALS.unknownJob(id) });

	/** Joins the calls waiting on a job. Answers how to leave. */
	const joined = (id: string, wake: () => void): (() => void) => {
		let waiting = waiters.get(id);
		if (waiting === undefined) {
			const first = new Set<() => void>();
			waiters.set(id, first);
			// One listener a job, however many waits.
			void jobs.wait(id).then(() => {
				waiters.delete(id);
				for (const woken of first) woken();
			});
			waiting = first;
		}
		const among = waiting;
		among.add(wake);
		return () => among.delete(wake);
	};
	/** Until the job ends, `seconds` pass or the call is cancelled. An end meanwhile is this call's to answer. */
	const waited = (id: string, seconds: number | undefined, signal: AbortSignal): Promise<void> =>
		new Promise<void>((resolve) => {
			if (signal.aborted) {
				resolve();
				return;
			}
			let cancelTimer = (): void => {};
			let leave = (): void => {};
			const done = (): void => {
				cancelTimer();
				leave();
				signal.removeEventListener("abort", done);
				resolve();
			};
			signal.addEventListener("abort", done, { once: true });
			if (seconds !== undefined) cancelTimer = scheduler.schedule(seconds * 1000, done);
			leave = joined(id, done);
		});
	/** Ends a call that waited. A cancelled call answers nothing, so an end held for it goes to a reminder. */
	const closed = (id: string, signal: AbortSignal): void => {
		const wasHeld = held.delete(id);
		if (!signal.aborted) return;
		const job = wasHeld ? jobs.get(id) : undefined;
		if (job !== undefined) ports.remind?.(job, jobEnded(job));
		signal.throwIfAborted();
	};
	const waitOf = (asked: number | undefined, most: number): number => Math.min(asked ?? most, caps.maxWaitSeconds);
	/** The drift port's first read. A cancelled call goes no further. */
	const began = async (call: Invocation<C>): Promise<(() => Promise<DriftSeen>) | undefined> => {
		const asked = ports.drift?.(call.context).catch(() => undefined);
		const after = asked === undefined ? undefined : await raced(asked, call.signal);
		call.signal.throwIfAborted();
		return after;
	};
	/** The drift port's answer, once the command was given its time. */
	const drifted = async (after: (() => Promise<DriftSeen>) | undefined, signal: AbortSignal): Promise<Drift> => {
		if (ports.drift === undefined || signal.aborted) return {};
		const unread: DriftSeen = { unread: true };
		if (after === undefined) return driftFields(unread);
		// A cancelled call answers nothing.
		const seen = await raced(
			after().catch(() => unread),
			signal,
		).catch(() => undefined);
		return seen === undefined ? {} : driftFields(seen);
	};

	/** A job's status with the last rows of `picked` that fit. */
	const tailAnswer = (id: string, picked: (output: JobOutput) => Row[], drift: Drift, room: number | undefined) => {
		const job = jobs.get(id);
		const output = jobs.output(id);
		if (job === undefined || output === undefined) return unknown(id);
		const status = statusOf(job, scheduler.nowMs(), output);
		const answer = (rows: readonly Row[]): Json => ({
			...status,
			output: plainText(rows),
			shown: shownSpan(rows, output.lines + 1),
			...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
			...drift,
		});
		const rows = fittedRows(picked(output), false, (kept) => fitsRoom(room, answer(kept)));
		return { ok: true as const, value: answer(rows) };
	};

	const tools = [
		tool(descriptors.run_command, async (input, call): Promise<Ran> => {
			const { command, cwd, wait, interactive } = input as RunCommandInput;
			const place = await placed(cwd);
			if (!place.ok) return place;
			const after = await began(call);
			const who = ports.owner(call.context);
			const started = await jobs.start({
				...who,
				command,
				folder: place.folder,
				program: shell.program,
				args: [...shell.args, command],
				env: ports.env(call.context),
				...(interactive === true ? { stdin: "pipe" as const } : {}),
			});
			if ("refused" in started) {
				if (started.refused === "tooMany") {
					const running = jobs.list(who.owner).filter((job) => job.state !== "ended").length;
					return { ok: false, error: SHELL_REFUSALS.tooManyJobs(running) };
				}
				if (started.refused === "uncontained") return { ok: false, error: SHELL_REFUSALS.uncontained() };
				return { ok: false, error: SHELL_REFUSALS.launchFailed() };
			}
			const { id } = started.job;
			const seconds = waitOf(wait, interactive === true ? caps.writeWaitSeconds : caps.waitSeconds);
			if (seconds > 0) await waited(id, seconds, call.signal);
			const drift = await drifted(after, call.signal);
			// A cancelled command does not run on.
			if (call.signal.aborted) void jobs.stop(id);
			closed(id, call.signal);
			return tailAnswer(
				id,
				(output) => pickedRows(output.text, output.droppedLines + 1, { limit: caps.lines }).rows,
				drift,
				call.room,
			);
		}),

		tool(descriptors.read_job, async (input, call): Promise<Ran> => {
			const { job: id, offset, limit, pattern, mode, wait } = input as ReadJobInput;
			const asked = owned(id, call);
			if (asked === undefined) return unknown(id);
			const finder = pattern === undefined ? undefined : lineFinder(pattern, mode ?? "text");
			if (finder !== undefined && !finder.ok) return finder;
			const seconds = waitOf(wait, 0);
			if (seconds > 0 && asked.state !== "ended") {
				await waited(id, seconds, call.signal);
				closed(id, call.signal);
			}
			const job = jobs.get(id);
			const output = jobs.output(id);
			if (job === undefined || output === undefined) return unknown(id);
			const status = statusOf(job, scheduler.nowMs(), output);
			const page = pickedRows(output.text, output.droppedLines + 1, {
				...(offset === undefined ? {} : { offset }),
				limit: limit ?? caps.lines,
				...(finder === undefined ? {} : { find: finder.find }),
				...(finder?.lineCap === undefined ? {} : { findCap: finder.lineCap }),
			});
			const answer = (rows: readonly Row[]): Json => ({
				...status,
				text: numberedText(rows),
				shown: shownSpan(rows, offset ?? output.lines + 1),
				...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
				...(page.matches === undefined ? {} : { matches: page.matches }),
				...(page.scanIncomplete === true ? { scanIncomplete: true } : {}),
			});
			const rows = fittedRows(page.rows, offset !== undefined, (kept) => fitsRoom(call.room, answer(kept)));
			return { ok: true, value: answer(rows) };
		}),

		tool(descriptors.write_job, async (input, call): Promise<Ran> => {
			const { job: id, text, end, wait } = input as WriteJobInput;
			const asked = owned(id, call);
			if (asked === undefined) return unknown(id);
			if (asked.input === undefined) return { ok: false, error: SHELL_REFUSALS.noInput(id) };
			if (asked.input !== "open") return { ok: false, error: SHELL_REFUSALS.inputClosed(id) };
			const before = jobs.output(id);
			if (before === undefined) return unknown(id);
			const from = nextLine(before);
			const after = await began(call);
			if (text !== undefined && jobs.write(id, text) !== true)
				return { ok: false, error: SHELL_REFUSALS.inputClosed(id) };
			if (end === true) jobs.closeInput(id);
			const seconds = waitOf(wait, caps.writeWaitSeconds);
			if (seconds > 0) await waited(id, seconds, call.signal);
			const drift = await drifted(after, call.signal);
			closed(id, call.signal);
			/** The last rows from the write on. */
			const since = (output: JobOutput): Row[] =>
				pickedRows(output.text, output.droppedLines + 1, {
					offset: Math.max(from, output.lines + 1 - caps.lines),
					limit: caps.lines,
				}).rows;
			return tailAnswer(id, since, drift, call.room);
		}),

		tool(descriptors.stop_job, async (input, call): Promise<Ran> => {
			const { job: id } = input as StopJobInput;
			if (owned(id, call) === undefined) return unknown(id);
			void jobs.stop(id);
			await waited(id, undefined, call.signal);
			closed(id, call.signal);
			const stopped = jobs.get(id);
			if (stopped === undefined) return unknown(id);
			return { ok: true, value: statusOf(stopped, scheduler.nowMs()) };
		}),

		tool(descriptors.list_jobs, async (_input, call): Promise<Ran> => {
			const nowMs = scheduler.nowMs();
			const listed: ListedJob[] = jobs.list(ports.owner(call.context).owner).map((job) => ({
				...statusOf(job, nowMs),
				command: job.command,
				cwd: cwdOf(job),
				...(job.input === "open" ? { interactive: true as const } : {}),
			}));
			return { ok: true, value: { jobs: listed } };
		}),
	];

	return {
		tools,
		ended: (job) => {
			if ((waiters.get(job.id)?.size ?? 0) > 0) held.add(job.id);
			else ports.remind?.(job, jobEnded(job));
		},
	};
}
