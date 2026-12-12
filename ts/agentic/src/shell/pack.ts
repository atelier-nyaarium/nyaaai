// Commands as jobs over each caller's root.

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
	/** The caller's root. */
	folder(context: C): Folder;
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

/** One job's state. */
interface JobRecord {
	/** Next line to show. Moves forward only. */
	cursor: number;
	watch: Watch;
	/** Waiting calls that take its end. */
	waiting: number;
	/** The end is a waiting call's to answer. */
	heldEnd: boolean;
	/** `ended` was told. */
	ended: boolean;
	/** Reminders not yet delivered, oldest first. */
	queue: Array<{ job: Job; reminder: Reminder }>;
	/** A delivery is running. */
	posting: boolean;
	/** Waiting calls, woken at the job's end. */
	wakes: Set<() => void> | undefined;
}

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
	const { jobs, shell } = ports;
	const caps = cappedBy(ports.caps);
	const scheduler = ports.scheduler ?? systemScheduler;
	/** A folder in the root starts with it. */
	const underOf = (root: string): string => (root.endsWith("/") ? root : `${root}/`);
	const descriptors = shellDescriptors(shell.name, caps);
	const tool = (descriptor: Declared, run: Tool<C>["run"]): Tool<C> => ({ descriptor, run });
	/** Per job id. */
	const records = new Map<string, JobRecord>();
	/** Starts in flight that want reminders, per owner. */
	const starting = new Map<string, number>();
	const fresh = (watch: Watch, waiting: number, ended: boolean): JobRecord => ({
		cursor: 1,
		watch,
		waiting,
		heldEnd: false,
		ended,
		queue: [],
		posting: false,
		wakes: undefined,
	});
	/** The job's record, made on first use for a job started elsewhere. */
	const recordOf = (id: string): JobRecord | undefined => {
		const known = records.get(id);
		if (known !== undefined) return known;
		const job = jobs.get(id);
		if (job === undefined) return undefined;
		const made = fresh(
			{ interval: 0, mute: undefined, finder: undefined, timer: undefined },
			0,
			job.state === "ended",
		);
		records.set(id, made);
		return made;
	};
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
	const placed = async (folder: Folder, raw: string | undefined): Promise<Placed> => {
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
		return { ok: true, path: real.path === "." ? folder.root : `${underOf(folder.root)}${real.path}` };
	};
	/** A job this caller owns. */
	const owned = (id: string, call: Invocation<C>): Job | undefined => {
		const job = jobs.get(id);
		return job === undefined || job.owner !== ports.owner(call.context).owner ? undefined : job;
	};
	/** Another root's job keeps its folder. */
	const cwdOf = (job: Job, root: string): string => {
		if (job.folder === root) return ".";
		const under = underOf(root);
		return job.folder.startsWith(under) ? job.folder.slice(under.length) : job.folder;
	};
	const unknown = (id: string): Ran => ({ ok: false, error: SHELL_REFUSALS.unknownJob(id) });
	const disarm = (watch: Watch): void => {
		watch.timer?.();
		watch.timer = undefined;
	};
	/** Drops the record of each job gone from `jobs`. */
	const forget = (): void => {
		for (const [id, rec] of records) {
			if (jobs.get(id) !== undefined) continue;
			disarm(rec.watch);
			records.delete(id);
		}
	};
	/** Counts the owner's unended jobs with reminders on, but `except`. */
	const onReminders = (owner: string, except?: string): number =>
		jobs
			.list(owner)
			.filter(
				(job) => job.state !== "ended" && job.id !== except && (records.get(job.id)?.watch.interval ?? 0) > 0,
			).length;
	const heldReminders = (seconds: number): number =>
		seconds === 0 ? 0 : Math.max(seconds, caps.minRemindersSeconds);

	/**
	 * Runs `work` from the job's cursor and moves the cursor to its `next`. A counted call gives
	 * its count back through `answer` once `work` returns, in the same step, so an end it shows is
	 * its own.
	 */
	const windowed = <T>(
		id: string,
		answer: () => boolean,
		work: (cursor: number, job: Job, output: JobOutput) => { next: number; out: T },
	): T | undefined => {
		const rec = recordOf(id);
		if (rec === undefined) return undefined;
		const job = jobs.get(id);
		const output = jobs.output(id);
		if (job === undefined || output === undefined) return undefined;
		const { next, out } = work(rec.cursor, job, output);
		if (answer()) {
			rec.waiting -= 1;
			rec.heldEnd = false;
		}
		rec.cursor = Math.max(rec.cursor, next);
		return out;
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

	/** Draws the job's next reminder into its queue and moves its cursor past the lines taken. */
	function draw(rec: JobRecord, job: Job): void {
		if (ports.remind === undefined) return;
		const output = jobs.output(job.id);
		if (output === undefined) return;
		const first = output.droppedLines + 1;
		const start = Math.max(rec.cursor, first);
		const page = cursorRows(
			output.text,
			first,
			start,
			caps.lines,
			undefined,
			undefined,
			rec.watch.finder?.find,
			rec.watch.finder?.lineCap,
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
		rec.cursor = Math.max(rec.cursor, made.next);
		rec.queue.push({ job, reminder: made.reminder });
	}

	/**
	 * Delivers the job's queued reminders in order. A refused one stays owed while the job runs.
	 * An ended job keeps none.
	 */
	function drain(rec: JobRecord): void {
		const remind = ports.remind;
		if (remind === undefined || rec.posting) return;
		rec.posting = true;
		try {
			for (let head = rec.queue[0]; head !== undefined; head = rec.queue[0]) {
				let sent = true;
				try {
					remind(head.job, head.reminder);
				} catch {
					sent = false;
				}
				if (!sent && !rec.ended) return;
				rec.queue.shift();
			}
		} finally {
			rec.posting = false;
		}
	}

	/** Schedules the job's next reminder in place of any armed, or none when off or ended. */
	function arm(id: string, rec: JobRecord): void {
		disarm(rec.watch);
		if (rec.ended || rec.watch.interval <= 0) return;
		rec.watch.timer = scheduler.schedule(rec.watch.interval * 1000, () => fire(id, rec));
	}

	/** One timer firing. */
	function fire(id: string, rec: JobRecord): void {
		rec.watch.timer = undefined;
		if (rec.ended || rec.watch.interval <= 0) return;
		const job = jobs.get(id);
		// The end posts an ended job's reminder.
		const running = job !== undefined && job.state !== "ended";
		// A waiting call answers with this output. An owed reminder goes in place of a new one.
		if (running && rec.waiting === 0 && rec.queue.length === 0) draw(rec, job);
		drain(rec);
		if (running) arm(id, rec);
	}

	/** Joins the calls woken at a job's end. Answers how to leave. */
	const joined = (id: string, rec: JobRecord, wake: () => void): (() => void) => {
		let wakes = rec.wakes;
		if (wakes === undefined) {
			const first = new Set<() => void>();
			rec.wakes = first;
			const wake = (): void => {
				rec.wakes = undefined;
				for (const woken of first) woken();
			};
			// One listener a job, however many waits.
			void jobs.wait(id).then(wake, wake);
			wakes = first;
		}
		const among = wakes;
		among.add(wake);
		return () => among.delete(wake);
	};
	/** Until the job ends, `seconds` pass or the call is cancelled. */
	const waited = (id: string, rec: JobRecord, seconds: number | undefined, signal: AbortSignal): Promise<void> =>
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
			leave = joined(id, rec, done);
		});
	/**
	 * Counts a call among those waiting on the job, unless its end was told. That end is then
	 * either this call's to answer or already a reminder.
	 */
	const claimed = (rec: JobRecord): boolean => {
		if (rec.ended) return false;
		rec.waiting += 1;
		return true;
	};
	/** A counted call leaves the job unanswered. The last one out sends a held end to a reminder. */
	const abandoned = (id: string, rec: JobRecord): void => {
		rec.waiting -= 1;
		if (rec.waiting > 0 || !rec.heldEnd) return;
		rec.heldEnd = false;
		const job = jobs.get(id);
		if (job === undefined) return;
		draw(rec, job);
		drain(rec);
	};
	/**
	 * Runs a call on a job. `answer` hands a counted call's count to the step that answers.
	 * A call that leaves any other way, thrown or cancelled, gives it back unanswered.
	 */
	const claiming = async (
		id: string,
		rec: JobRecord,
		counted: boolean,
		run: (answer: () => boolean) => Promise<Ran>,
	): Promise<Ran> => {
		let owed = counted;
		const answer = (): boolean => {
			const was = owed;
			owed = false;
			return was;
		};
		try {
			return await run(answer);
		} finally {
			if (owed) abandoned(id, rec);
		}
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
			Promise.resolve()
				.then(after)
				.catch(() => unread),
			signal,
		).catch(() => undefined);
		return seen === undefined ? {} : driftFields(seen);
	};

	/** A job's status with the first rows of its unread window that fit. Moves the cursor past them. */
	const unreadAnswer = (id: string, answer: () => boolean, drift: Drift, room: number | undefined): Ran => {
		const value = windowed(id, answer, (cursor, job, output) => {
			const first = output.droppedLines + 1;
			const page = cursorRows(output.text, first, Math.max(cursor, first), caps.lines);
			const status = statusOf(job, scheduler.nowMs(), output);
			const shown = (rows: readonly Row[]): Json => ({
				...status,
				output: plainText(rows),
				shown: shownSpan(rows, page.start),
				...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
				...drift,
			});
			const rows = fittedRows(page.rows, true, (kept) => fitsRoom(room, shown(kept)));
			return { next: nextAfter(job, output, page, rows), out: shown(rows) };
		});
		return value === undefined ? unknown(id) : { ok: true as const, value };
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
			const place = await placed(ports.folder(call.context), cwd);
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
			const seconds = waitOf(wait, caps.waitSeconds);
			const waits = seconds > 0;
			let after: Awaited<ReturnType<typeof began>>;
			let started: Awaited<ReturnType<typeof jobs.start>>;
			try {
				after = await began(call);
				started = await jobs.start(
					{
						...who,
						command,
						folder: place.path,
						program: shell.program,
						args: [...shell.args, command],
						env: ports.env(call.context),
						stdin: "pipe",
					},
					// The record and this call's wait are in before the job can end.
					(job) => {
						const watch: Watch = { interval, mute: muted, finder: made, timer: undefined };
						records.set(job.id, fresh(watch, waits ? 1 : 0, false));
						// Counted by its record from here.
						if (holdsStart) releaseStart(who.owner);
						holdsStart = false;
					},
				);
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
			const rec = records.get(id);
			if (rec === undefined) return unknown(id);
			return claiming(id, rec, waits, async (answer) => {
				arm(id, rec);
				if (waits) await waited(id, rec, seconds, call.signal);
				const drift = await drifted(after, call.signal);
				// A cancelled command does not run on.
				if (call.signal.aborted) void jobs.stop(id);
				call.signal.throwIfAborted();
				return unreadAnswer(id, answer, drift, call.room);
			});
		}),

		tool(descriptors.read_job, async (input, call): Promise<Ran> => {
			const { job: id, offset, limit: most, pattern, wait } = input as ReadJobInput;
			const asked = owned(id, call);
			if (asked === undefined) return unknown(id);
			const finder = pattern === undefined ? undefined : lineFinder(pattern);
			if (finder !== undefined && !finder.ok) return finder;
			const rec = recordOf(id);
			if (rec === undefined) return unknown(id);
			const seconds = waitOf(wait, 0);
			const waits = seconds > 0 && asked.state !== "ended";
			const limit = most ?? caps.lines;
			const render = (job: Job, output: JobOutput, from: number): { next: number; out: Json } => {
				const status = statusOf(job, scheduler.nowMs(), output);
				const first = output.droppedLines + 1;
				const page = cursorRows(
					output.text,
					first,
					Math.max(from, first),
					limit,
					finder?.find,
					finder?.lineCap,
				);
				const answer = (rows: readonly Row[]): Json => ({
					...status,
					text: numberedText(rows),
					shown: shownSpan(rows, page.start),
					...(output.droppedLines > 0 ? { dropped: output.droppedLines } : {}),
					...(page.matches === undefined ? {} : { matches: page.matches }),
					...(page.scanIncomplete === true ? { scanIncomplete: true } : {}),
				});
				const rows = fittedRows(page.rows, true, (kept) => fitsRoom(call.room, answer(kept)));
				return { next: nextAfter(job, output, page, rows), out: answer(rows) };
			};
			// Only a read from the cursor shows the end's lines, so only it takes the end.
			const counted = waits && offset === undefined && claimed(rec);
			return claiming(id, rec, counted, async (answer) => {
				if (waits) await waited(id, rec, seconds, call.signal);
				call.signal.throwIfAborted();
				if (offset === undefined) {
					const value = windowed(id, answer, (cursor, job, output) => render(job, output, cursor));
					return value === undefined ? unknown(id) : { ok: true, value };
				}
				// A peek leaves the cursor.
				const job = jobs.get(id);
				const output = jobs.output(id);
				if (job === undefined || output === undefined) return unknown(id);
				return { ok: true, value: render(job, output, offset).out };
			});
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
			const rec = recordOf(id);
			if (rec === undefined) return unknown(id);
			const counted = seconds > 0 && claimed(rec);
			return claiming(id, rec, counted, async (answer) => {
				if (seconds > 0) await waited(id, rec, seconds, call.signal);
				const drift = await drifted(after, call.signal);
				call.signal.throwIfAborted();
				return unreadAnswer(id, answer, drift, call.room);
			});
		}),

		tool(descriptors.stop_job, async (input, call): Promise<Ran> => {
			const { job: id } = input as StopJobInput;
			if (owned(id, call) === undefined) return unknown(id);
			// Named here, so its end is told. Its answer shows no lines, so the end goes to a reminder.
			const rec = recordOf(id);
			if (rec === undefined) return unknown(id);
			void jobs.stop(id);
			await waited(id, rec, undefined, call.signal);
			call.signal.throwIfAborted();
			const stopped = jobs.get(id);
			if (stopped === undefined) return unknown(id);
			return { ok: true, value: statusOf(stopped, scheduler.nowMs()) };
		}),

		tool(descriptors.list_jobs, async (_input, call): Promise<Ran> => {
			const nowMs = scheduler.nowMs();
			const { root } = ports.folder(call.context);
			const listed: ListedJob[] = jobs.list(ports.owner(call.context).owner).map((job) => {
				const watch = records.get(job.id)?.watch;
				const running = job.state === "ended" ? {} : { reminders: watch?.interval ?? 0 };
				return {
					...statusOf(job, nowMs),
					command: job.command,
					cwd: cwdOf(job, root),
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
			// An absent mute keeps the one set, an empty one clears it.
			const made = mute === undefined || mute === "" ? undefined : lineFinder(mute);
			if (made !== undefined && !made.ok) return made;
			if (job.state === "ended") {
				return { ok: true, value: setStatus(job, 0, undefined) };
			}
			const rec = recordOf(id);
			if (rec === undefined) return unknown(id);
			const { watch } = rec;
			const asked = reminders === undefined ? undefined : heldReminders(reminders);
			if (watch.interval === 0 && asked !== undefined && asked > 0) {
				const owner = ports.owner(call.context).owner;
				const count = onReminders(owner, id) + startingOf(owner);
				if (count >= caps.reminderJobs) return { ok: false, error: SHELL_REFUSALS.tooManyReminders(count) };
			}
			if (asked !== undefined) watch.interval = asked;
			if (mute !== undefined) {
				watch.mute = mute === "" ? undefined : mute;
				watch.finder = made;
			}
			if (asked !== undefined) arm(id, rec);
			// A reminder still owed goes out now, whether or not a timer comes.
			drain(rec);
			return { ok: true, value: setStatus(job, watch.interval, watch.mute) };
		}),
	];

	return {
		tools,
		// A job with no record was started elsewhere and never asked about: its end is not told.
		ended: (job) => {
			const rec = records.get(job.id);
			if (rec === undefined) return;
			rec.ended = true;
			disarm(rec.watch);
			if (rec.waiting > 0) rec.heldEnd = true;
			else draw(rec, job);
			drain(rec);
		},
	};
}
