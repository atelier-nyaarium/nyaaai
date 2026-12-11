// Commands as jobs over one root.

import { numberText } from "@nyaaai/contract/number";
import { collapsedLine, neutralizeTags, reminderBlock } from "@nyaaai/contract/reminder";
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
	SetJobRemindersInput,
	SetJobRemindersOutput,
	StopJobInput,
	WriteJobInput,
	WriteJobOutput,
} from "@nyaaai/contract/shapes/shell";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { sliceText, textLength } from "@nyaaai/contract/text";
import { type Scheduler, systemScheduler } from "@nyaaai/contract/time";
import type { Folder } from "@nyaaai/process/folder";
import type { Job, JobEnd, JobOutput, JobOwner, Jobs } from "@nyaaai/process/jobs";
import type { Shell } from "@nyaaai/process/shell";
import { type Finder, lineFinder } from "../files/grep";
import { raced } from "../models/view";
import {
	shellInputClosed,
	shellInputClosedFix,
	shellLaunchFailed,
	shellLaunchFailedFix,
	shellListJobs,
	shellReadJob,
	shellRunCommand,
	shellSetJobReminders,
	shellStopJob,
	shellTooManyReminders,
	shellTooManyRemindersFix,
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
import { type CursorRead, cursorRows, fittedRows, numberedText, plainText, type Row, shownSpan } from "./lines";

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
	/** `reminders` of `run_command` when not given. */
	remindersSeconds?: number;
	/** Least `reminders` above 0. */
	minRemindersSeconds?: number;
	/** Most unended jobs with reminders on, per owner. */
	reminderJobs?: number;
	/** Most characters of one rendered reminder. */
	reminderChars?: number;
}

/** What a command changed among the tracked files. */
export type DriftSeen = { changed: readonly string[] } | { unread: true };

/** `C` is host application context. */
export interface ShellPorts<C> {
	folder: Folder;
	jobs: Jobs;
	/** Its `owner` alone decides whose job is whose. */
	owner(context: C): JobOwner;
	/** A command's whole environment. */
	env(context: C): Readonly<Record<string, string>>;
	shell: Shell;
	/** Runs the waits and reminder timers, and is the clock of each status. */
	scheduler?: Pick<Scheduler, "schedule" | "nowMs">;
	caps?: ShellCaps;
	/** Called before a command; its answer after. */
	drift?(context: C): Promise<() => Promise<DriftSeen>>;
	/** Posts a job's progress or end reminder. */
	remind?(job: Job, reminder: Reminder): void;
}

export interface ShellPack<C> {
	tools: Tool<C>[];
	/** For the listener of `jobs`. An end goes to a call waiting on the job, else to `remind`. */
	ended(job: Job): void;
}

type Placed = { ok: true; path: string } | { ok: false; error: ToolFailure };

type Drift = { changed?: string[]; status?: "unread" };

/** One job's progress reminders. */
interface Watch {
	/** Seconds, 0 off. */
	interval: number;
	mute: string | undefined;
	finder: Mute | undefined;
	timer: (() => void) | undefined;
}

/** A compiled mute filter. */
type Mute = Extract<Finder, { ok: true }>;

////////////////////////////////
//  Constants

export const SHELL_CAPS: Required<ShellCaps> = {
	waitSeconds: 30,
	maxWaitSeconds: 600,
	writeWaitSeconds: 2,
	lines: 500,
	remindersSeconds: 600,
	minRemindersSeconds: 60,
	reminderJobs: 8,
	reminderChars: 8_000,
};

const RUNS_ALONE = {} as const;

const CONCURRENT = { concurrent: true } as const;

/** Tags escaped in a reminder's output. */
const OUTPUT_TAGS = ["output", "job"];

////////////////////////////////
//  Functions & Helpers

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

/** Each cap, or its default. */
const cappedBy = (caps: ShellCaps = {}): Required<ShellCaps> => ({
	waitSeconds: caps.waitSeconds ?? SHELL_CAPS.waitSeconds,
	maxWaitSeconds: caps.maxWaitSeconds ?? SHELL_CAPS.maxWaitSeconds,
	writeWaitSeconds: caps.writeWaitSeconds ?? SHELL_CAPS.writeWaitSeconds,
	lines: caps.lines ?? SHELL_CAPS.lines,
	remindersSeconds: caps.remindersSeconds ?? SHELL_CAPS.remindersSeconds,
	minRemindersSeconds: caps.minRemindersSeconds ?? SHELL_CAPS.minRemindersSeconds,
	reminderJobs: caps.reminderJobs ?? SHELL_CAPS.reminderJobs,
	reminderChars: caps.reminderChars ?? SHELL_CAPS.reminderChars,
});

/** Refusals of the shell pack. */
export const SHELL_REFUSALS = {
	tooManyReminders: (count: number) =>
		failure("tooManyReminders", shellTooManyReminders({ count: numberText(count) }), shellTooManyRemindersFix),
	launchFailed: () => failure("launchFailed", shellLaunchFailed, shellLaunchFailedFix),
	uncontained: () => failure("uncontained", shellUncontained, shellUncontainedFix),
	unknownJob: (job: string) => failure("unknownJob", shellUnknownJob({ job }), shellUnknownJobFix),
	inputClosed: (job: string) => failure("inputClosed", shellInputClosed({ job }), shellInputClosedFix),
} as const;

/** Listings for `shell`, with the caps' numbers. */
export function shellDescriptors(shell: string, caps?: ShellCaps) {
	const resolved = cappedBy(caps);
	const wait = numberText(resolved.waitSeconds);
	const maxWait = numberText(resolved.maxWaitSeconds);
	const writeWait = numberText(resolved.writeWaitSeconds);
	const reminders = numberText(resolved.remindersSeconds);
	const minReminders = numberText(resolved.minRemindersSeconds);
	const limit = numberText(resolved.lines);
	return {
		run_command: declared(
			"run_command",
			shellRunCommand({ shell, wait, maxWait, reminders, minReminders }),
			RunCommandInput,
			RunCommandOutput,
			{},
			RUNS_ALONE,
		),
		read_job: declared("read_job", shellReadJob({ limit, maxWait }), ReadJobInput, ReadJobOutput, {}, CONCURRENT),
		write_job: declared(
			"write_job",
			shellWriteJob({ wait: writeWait, maxWait }),
			WriteJobInput,
			WriteJobOutput,
			{},
			RUNS_ALONE,
		),
		stop_job: declared("stop_job", shellStopJob, StopJobInput, JobStatus, {}, RUNS_ALONE),
		list_jobs: declared("list_jobs", shellListJobs, ListJobsInput, ListJobsOutput, {}, CONCURRENT),
		set_job_reminders: declared(
			"set_job_reminders",
			shellSetJobReminders({ minReminders }),
			SetJobRemindersInput,
			SetJobRemindersOutput,
			{},
			RUNS_ALONE,
		),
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

/** XML attribute text. */
const escaped = (value: string): string =>
	value.replaceAll("&", "&amp;").replaceAll('"', "&quot;").replaceAll("<", "&lt;");

/** A command in a reminder: one line, cut to 40 characters when over 60. */
function commandText(command: string): string {
	const flat = collapsedLine(command);
	if (textLength(flat) <= 60) return flat;
	return `${sliceText(flat, 0, 40)}...[truncated]`;
}

/** A job's tag line. */
function jobTag(
	job: Job,
	status: JobStatus,
	start: number,
	through: number,
	muted: number,
	unread: number,
	dropped: number,
): string {
	const parts = [`id="${escaped(job.id)}"`, `command="${escaped(commandText(job.command))}"`, `state="${job.state}"`];
	if (job.end !== undefined) {
		const end = endFields(job.end);
		parts.push(`end="${end.end}"`);
		if (end.code !== undefined) parts.push(`code="${numberText(end.code)}"`);
		if (end.signal !== undefined) parts.push(`signal="${numberText(end.signal)}"`);
	}
	parts.push(`seconds="${numberText(status.seconds)}"`);
	if (job.state !== "ended" && status.quiet !== undefined) parts.push(`quiet="${numberText(status.quiet)}"`);
	if (through >= start) parts.push(`lines="${numberText(start)}-${numberText(through)}"`);
	parts.push(`muted="${numberText(muted)}"`, `unread="${numberText(unread)}"`);
	if (dropped > 0) parts.push(`dropped="${numberText(dropped)}"`);
	return `<job ${parts.join(" ")}/>`;
}

////////////////
//  Functions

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
	/** Next line to show, per job. */
	const cursors = new Map<string, number>();
	/** Progress reminders, per job. */
	const watches = new Map<string, Watch>();
	/** Jobs whose end came before their watch, by id. */
	const early = new Set<string>();
	/** Starts in flight that want reminders, per owner. */
	const starting = new Map<string, number>();
	const cursorOf = (id: string): number => cursors.get(id) ?? 1;
	const watchOf = (id: string): Watch | undefined => watches.get(id);
	const startingOf = (owner: string): number => starting.get(owner) ?? 0;
	const holdStart = (owner: string): void => {
		starting.set(owner, startingOf(owner) + 1);
	};
	const releaseStart = (owner: string): void => {
		const left = startingOf(owner) - 1;
		if (left <= 0) starting.delete(owner);
		else starting.set(owner, left);
	};
	/** `cwd` as a real folder in the root. */
	const placed = async (raw: string | undefined): Promise<Placed> => {
		const asked = raw ?? ".";
		const real = await folder.resolve(asked);
		if (!real.ok) return { ok: false, error: unresolvedRefusal(asked, real.why) };
		const probe = await folder.list(real.path, 0);
		if (!probe.ok) {
			if (probe.why === "notFolder" || probe.why === "notFile")
				return { ok: false, error: PATH_REFUSALS.notFolder(asked) };
			if (probe.why === "failed") return { ok: false, error: PATH_REFUSALS.ioFailed(asked, probe.code) };
			return { ok: false, error: PATH_REFUSALS.missing(asked) };
		}
		return { ok: true, path: real.path === "." ? root : `${under}${real.path}` };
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
	const disarm = (watch: Watch): void => {
		watch.timer?.();
		watch.timer = undefined;
	};
	/** Drops the cursor, watch and early end of each job gone from `jobs`. */
	const forget = (): void => {
		for (const id of cursors.keys()) if (jobs.get(id) === undefined) cursors.delete(id);
		for (const id of early) if (jobs.get(id) === undefined) early.delete(id);
		for (const [id, watch] of watches) {
			if (jobs.get(id) !== undefined) continue;
			disarm(watch);
			watches.delete(id);
		}
	};
	/** Unended jobs of the owner with reminders on. */
	const onReminders = (owner: string, except?: string): number =>
		jobs
			.list(owner)
			.filter((job) => job.state !== "ended" && job.id !== except && (watchOf(job.id)?.interval ?? 0) > 0).length;
	const heldReminders = (seconds: number): number =>
		seconds === 0 ? 0 : Math.max(seconds, caps.minRemindersSeconds);

	/** The window from a job's cursor. */
	const unread =
		(id: string) =>
		(output: JobOutput): CursorRead => {
			const first = output.droppedLines + 1;
			const start = Math.max(cursorOf(id), first);
			return cursorRows(output.text, first, start, caps.lines);
		};

	/** Moves a job's cursor to `nextAfter`. */
	const moved = (id: string, job: Job, output: JobOutput, page: CursorRead, kept: readonly Row[]): void => {
		cursors.set(id, nextAfter(job, output, page, kept));
	};

	/** The line after a window, or after the last row kept when fitting cut it. */
	function nextAfter(job: Job, output: JobOutput, page: CursorRead, kept: readonly Row[]): number {
		const last = kept[kept.length - 1];
		let next = last !== undefined && kept.length < page.rows.length ? last.number + 1 : page.next;
		// An unfinished last line shows again while the job runs.
		if (job.state !== "ended") next = Math.min(next, nextLine(output));
		return next;
	}

	/** A reminder's body from the rows a window keeps. */
	function body(
		job: Job,
		status: JobStatus,
		output: JobOutput,
		start: number,
		rows: readonly Row[],
		muted: number,
		next: number,
	): Reminder {
		const lastShown = rows.length > 0 ? (rows[rows.length - 1] as Row).number : 0;
		const through = Math.max(next - 1, lastShown);
		const unread = Math.max(0, output.lines - through);
		const lines: string[] = [];
		if (rows.length > 0) {
			lines.push("<output>");
			for (const row of rows) lines.push(neutralizeTags(row.text, OUTPUT_TAGS));
			lines.push("</output>");
		}
		lines.push(jobTag(job, status, start, through, muted, unread, output.droppedLines));
		return {
			...(unread > 0 ? { next: "read_job" } : {}),
			lines,
			verbatim: true,
		};
	}

	/** Posts the job's next reminder and moves its cursor, back again if the port throws. */
	function post(job: Job): void {
		const remind = ports.remind;
		if (remind === undefined) return;
		const output = jobs.output(job.id);
		if (output === undefined) return;
		const watch = watchOf(job.id);
		const first = output.droppedLines + 1;
		const before = cursorOf(job.id);
		const start = Math.max(before, first);
		const page = cursorRows(
			output.text,
			first,
			start,
			caps.lines,
			undefined,
			undefined,
			watch?.finder?.find,
			watch?.finder?.lineCap,
		);
		const status = statusOf(job, scheduler.nowMs(), output);
		const muted = (kept: readonly Row[], next: number): number => {
			const lastShown = kept.length > 0 ? (kept[kept.length - 1] as Row).number : 0;
			const through = Math.max(next - 1, lastShown);
			return page.hiddenLines.filter((line) => line >= page.start && line <= through).length;
		};
		const build = (kept: readonly Row[]): { next: number; reminder: Reminder } => {
			const next = nextAfter(job, output, page, kept);
			return { next, reminder: body(job, status, output, page.start, kept, muted(kept, next), next) };
		};
		const fits = (kept: readonly Row[]): boolean =>
			textLength(reminderBlock(build(kept).reminder)) <= caps.reminderChars;
		const rows = fittedRows(page.rows, true, fits);
		const made = build(rows);
		// The cursor moves before the port call.
		cursors.set(job.id, made.next);
		try {
			remind(job, made.reminder);
		} catch {
			// Undo only if nothing moved the cursor since.
			if (cursors.get(job.id) === made.next) cursors.set(job.id, before);
		}
	}

	/** Schedules the job's next reminder. */
	function arm(id: string): void {
		const watch = watchOf(id);
		if (watch === undefined || watch.interval <= 0) return;
		disarm(watch);
		watch.timer = scheduler.schedule(watch.interval * 1000, () => fire(id));
	}

	/** One timer firing. */
	function fire(id: string): void {
		const watch = watchOf(id);
		if (watch === undefined || watch.interval <= 0) return;
		watch.timer = undefined;
		const job = jobs.get(id);
		if (job === undefined) {
			watches.delete(id);
			return;
		}
		// The end posts an ended job's reminder. The watch stays for its mute.
		if (job.state === "ended") return;
		// A waiting call answers with this output.
		if ((waiters.get(id)?.size ?? 0) > 0) {
			arm(id);
			return;
		}
		try {
			post(job);
		} finally {
			arm(id);
		}
	}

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
		if (job !== undefined) post(job);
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

	/** A job's status with the first rows of its unread window that fit. Moves the cursor past them. */
	const unreadAnswer = (
		id: string,
		read: (output: JobOutput) => CursorRead,
		drift: Drift,
		room: number | undefined,
	): Ran => {
		const job = jobs.get(id);
		const output = jobs.output(id);
		if (job === undefined || output === undefined) return unknown(id);
		const page = read(output);
		const status = statusOf(job, scheduler.nowMs(), output);
		const answer = (rows: readonly Row[]): Json => ({
			...status,
			output: plainText(rows),
			shown: shownSpan(rows, page.start),
			...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
			...drift,
		});
		const rows = fittedRows(page.rows, true, (kept) => fitsRoom(room, answer(kept)));
		moved(id, job, output, page, rows);
		return { ok: true as const, value: answer(rows) };
	};

	/** A job's status with its reminder settings. */
	const setStatus = (job: Job, interval: number, mute: string | undefined): Json => ({
		...statusOf(job, scheduler.nowMs()),
		reminders: interval,
		...(mute === undefined ? {} : { mute }),
	});

	const tools = [
		tool(descriptors.run_command, async (input, call): Promise<Ran> => {
			const { command, cwd, wait, reminders, mute } = input as RunCommandInput;
			const muted = mute === undefined || mute === "" ? undefined : mute;
			const made = muted === undefined ? undefined : lineFinder(muted);
			if (made !== undefined && !made.ok) return made;
			forget();
			const place = await placed(cwd);
			if (!place.ok) return place;
			const interval = heldReminders(reminders ?? caps.remindersSeconds);
			const who = ports.owner(call.context);
			let holdsStart = false;
			if (interval > 0) {
				const count = onReminders(who.owner) + startingOf(who.owner);
				if (count >= caps.reminderJobs) return { ok: false, error: SHELL_REFUSALS.tooManyReminders(count) };
				holdStart(who.owner);
				holdsStart = true;
			}
			let after: Awaited<ReturnType<typeof began>>;
			let started: Awaited<ReturnType<typeof jobs.start>>;
			try {
				after = await began(call);
				started = await jobs.start({
					...who,
					command,
					folder: place.path,
					program: shell.program,
					args: [...shell.args, command],
					env: ports.env(call.context),
					stdin: "pipe",
				});
			} catch (error) {
				if (holdsStart) releaseStart(who.owner);
				throw error;
			}
			if ("refused" in started) {
				if (holdsStart) releaseStart(who.owner);
				if (started.refused === "uncontained") return { ok: false, error: SHELL_REFUSALS.uncontained() };
				return { ok: false, error: SHELL_REFUSALS.launchFailed() };
			}
			const { id } = started.job;
			watches.set(id, { interval, mute: muted, finder: made, timer: undefined });
			// The watch is in: a start in flight no longer counts.
			if (holdsStart) releaseStart(who.owner);
			const wasEarly = early.delete(id);
			const endedNow = jobs.get(id)?.state === "ended";
			if (!wasEarly && !endedNow) arm(id);
			const seconds = waitOf(wait, caps.waitSeconds);
			// The end came before the watch: a call that will not wait posts it now.
			if (wasEarly && seconds === 0) {
				const now = jobs.get(id);
				if (now !== undefined) post(now);
			}
			if (wasEarly && seconds > 0) held.add(id);
			if (seconds > 0) await waited(id, seconds, call.signal);
			const drift = await drifted(after, call.signal);
			// A cancelled command does not run on.
			if (call.signal.aborted) void jobs.stop(id);
			closed(id, call.signal);
			return unreadAnswer(id, unread(id), drift, call.room);
		}),

		tool(descriptors.read_job, async (input, call): Promise<Ran> => {
			const { job: id, offset, limit: most, pattern, wait } = input as ReadJobInput;
			const asked = owned(id, call);
			if (asked === undefined) return unknown(id);
			const finder = pattern === undefined ? undefined : lineFinder(pattern);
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
			const first = output.droppedLines + 1;
			const start = offset === undefined ? Math.max(cursorOf(id), first) : Math.max(offset, first);
			const limit = most ?? caps.lines;
			const page = cursorRows(output.text, first, start, limit, finder?.find, finder?.lineCap);
			const answer = (rows: readonly Row[]): Json => ({
				...status,
				text: numberedText(rows),
				shown: shownSpan(rows, page.start),
				...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
				...(page.matches === undefined ? {} : { matches: page.matches }),
				...(page.scanIncomplete === true ? { scanIncomplete: true } : {}),
			});
			const rows = fittedRows(page.rows, true, (kept) => fitsRoom(call.room, answer(kept)));
			if (offset === undefined) moved(id, job, output, page, rows);
			return { ok: true, value: answer(rows) };
		}),

		tool(descriptors.write_job, async (input, call): Promise<Ran> => {
			const { job: id, text, end, wait } = input as WriteJobInput;
			const asked = owned(id, call);
			if (asked === undefined) return unknown(id);
			if (asked.input !== "open") return { ok: false, error: SHELL_REFUSALS.inputClosed(id) };
			const after = await began(call);
			if (text !== undefined && jobs.write(id, text) !== true)
				return { ok: false, error: SHELL_REFUSALS.inputClosed(id) };
			if (end === true) jobs.closeInput(id);
			const seconds = waitOf(wait, caps.writeWaitSeconds);
			if (seconds > 0) await waited(id, seconds, call.signal);
			const drift = await drifted(after, call.signal);
			closed(id, call.signal);
			return unreadAnswer(id, unread(id), drift, call.room);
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
			const listed: ListedJob[] = jobs.list(ports.owner(call.context).owner).map((job) => {
				const watch = watchOf(job.id);
				const running = job.state === "ended" ? {} : { reminders: watch?.interval ?? 0 };
				return {
					...statusOf(job, nowMs),
					command: job.command,
					cwd: cwdOf(job),
					...running,
					...(job.state !== "ended" && watch?.mute !== undefined ? { mute: watch.mute } : {}),
				};
			});
			return { ok: true, value: { jobs: listed } };
		}),

		tool(descriptors.set_job_reminders, async (input, call): Promise<Ran> => {
			const { job: id, reminders, mute } = input as SetJobRemindersInput;
			const job = owned(id, call);
			if (job === undefined) return unknown(id);
			const watch = watchOf(id);
			let nextMute = watch?.mute;
			let nextFinder = watch?.finder;
			if (mute !== undefined) {
				if (mute === "") {
					nextMute = undefined;
					nextFinder = undefined;
				} else {
					const made = lineFinder(mute);
					if (!made.ok) return made;
					nextMute = mute;
					nextFinder = made;
				}
			}
			const current = watch?.interval ?? 0;
			if (job.state === "ended") {
				return { ok: true, value: setStatus(job, 0, undefined) };
			}
			let interval = current;
			if (reminders !== undefined) {
				const asked = heldReminders(reminders);
				if (asked > 0 && current === 0) {
					const owner = ports.owner(call.context).owner;
					const count = onReminders(owner, id) + startingOf(owner);
					if (count >= caps.reminderJobs) return { ok: false, error: SHELL_REFUSALS.tooManyReminders(count) };
				}
				interval = asked;
			}
			const made: Watch = { interval, mute: nextMute, finder: nextFinder, timer: watch?.timer };
			watches.set(id, made);
			if (reminders !== undefined) {
				disarm(made);
				if (interval > 0) arm(id);
			}
			return { ok: true, value: setStatus(job, interval, nextMute) };
		}),
	];

	return {
		tools,
		ended: (job) => {
			const watch = watchOf(job.id);
			if (watch !== undefined) disarm(watch);
			else early.add(job.id);
			if ((waiters.get(job.id)?.size ?? 0) > 0) held.add(job.id);
			else if (watch !== undefined) post(job);
		},
	};
}
