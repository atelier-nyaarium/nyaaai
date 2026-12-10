// Background commands a host owns.

import type { Ids } from "@nyaaai/contract/id";
import type { Clock } from "@nyaaai/contract/time";
import { type Exit, type Launched, type LaunchSpec, launch, stop } from "./spawn";
import { Spool, type SpoolRead, textOf } from "./spool";

////////////////////////////////
//  Interfaces & Types

/** Missing caps use defaults. */
export interface JobCaps {
	/** Output kept per job. */
	outputBytes?: number;
	/** Unended jobs per owner. */
	running?: number;
	/** Ended jobs kept per owner. */
	ended?: number;
	/** `stop`'s grace period. */
	graceMs?: number;
	/** `stopWhere` and `dispose`'s grace period. */
	shutdownGraceMs?: number;
}

/** Whose it is. The manager only compares these. */
export interface JobOwner {
	owner: string;
	run?: string;
	conversation?: string;
	workflow?: string;
}

export interface JobStart extends JobOwner {
	/** As listed. */
	command: string;
	folder: string;
	program: string;
	args: readonly string[];
	/** The marker is added last. */
	env: Readonly<Record<string, string>>;
	/** Stays open for `write`. Default: no input. */
	stdin?: "pipe";
}

export type JobEnd =
	| { how: "exited"; code: number | null }
	| { how: "signaled"; signal: number }
	/** Asked to. */
	| { how: "stopped" }
	/** Its exit went unseen. */
	| { how: "lost" };

export interface Job extends JobOwner {
	id: string;
	command: string;
	folder: string;
	pid: number;
	startedMs: number;
	marker: string;
	state: "running" | "stopping" | "ended";
	end?: JobEnd;
	endedMs?: number;
	/** Of a job started with a pipe. */
	input?: "open" | "closed";
	/** Of output so far, an unfinished last line counted. */
	lines: number;
	bytes: number;
	/** When output last came. */
	outputMs?: number;
}

export type JobRefused =
	| { refused: "tooMany" }
	| { refused: "launchFailed"; message: string }
	/** Nothing would end it with the host. */
	| { refused: "uncontained" }
	/** Disposed. */
	| { refused: "closed" }
	/** The journal could not record it. */
	| { refused: "journalFailed" };

export interface JobRead extends SpoolRead {
	/** Offset of the first kept byte. */
	start: number;
	/** Offset past the last byte. */
	end: number;
}

/** A job's kept output, streams merged. */
export interface JobOutput {
	text: string;
	/** Whole lines the cap dropped. The text starts in the next. */
	droppedLines: number;
	/** As a `Job` counts them, at this read. */
	lines: number;
	bytes: number;
}

/** What a later host kills after a crash. */
export interface JobJournal {
	/** A marker, recorded before the launch. */
	reserve(): Promise<string>;
	bind(marker: string, pid: number): Promise<void>;
	/** Never launched, or its tree is gone. */
	retire(marker: string): Promise<void>;
}

export interface JobsPorts {
	clock: Clock;
	ids: Ids;
	caps?: JobCaps;
	/** Environment name each job carries its marker under. */
	markerName?: string;
	journal?: JobJournal;
	/** Defaults to `launch`. */
	launch?: (spec: LaunchSpec) => Launched | Promise<Launched>;
	/** Told once per job; never awaited. */
	ended?: (job: Job) => void;
}

/** A job less what its spool counts. */
type Recorded = Omit<Job, "lines" | "bytes" | "outputMs">;

interface Held {
	job: Recorded;
	spool: Spool;
	child: Launched;
	/** Settles once the end is recorded and told. */
	done: Promise<void>;
	/** Order of ending. */
	endedAt?: number;
	stamp: { outputMs?: number };
}

////////////////////////////////
//  Constants

export const JOB_CAPS: Required<JobCaps> = {
	outputBytes: 1024 * 1024,
	running: 8,
	ended: 32,
	graceMs: 30_000,
	shutdownGraceMs: 5_000,
};

////////////////////////////////
//  Functions & Helpers

function endOf(exit: Exit): JobEnd {
	if ("unstarted" in exit) return { how: "lost" };
	return exit.signal === null ? { how: "exited", code: exit.code } : { how: "signaled", signal: exit.signal };
}

const viewed = ({ job, spool, stamp }: Held): Job => ({
	...job,
	lines: spool.lines,
	bytes: spool.end,
	...(stamp.outputMs === undefined ? {} : { outputMs: stamp.outputMs }),
});

////////////////////////////////
//  Classes

/** Every job dies with the host: a lifeline, and `dispose`. */
export class Jobs {
	private readonly held = new Map<string, Held>();
	/** Launches under way, per owner. */
	private readonly starting = new Map<string, number>();
	private readonly caps: Required<JobCaps>;
	private ends = 0;
	private closed = false;

	constructor(private readonly ports: JobsPorts) {
		const { caps } = ports;
		this.caps = {
			outputBytes: caps?.outputBytes ?? JOB_CAPS.outputBytes,
			running: caps?.running ?? JOB_CAPS.running,
			ended: caps?.ended ?? JOB_CAPS.ended,
			graceMs: caps?.graceMs ?? JOB_CAPS.graceMs,
			shutdownGraceMs: caps?.shutdownGraceMs ?? JOB_CAPS.shutdownGraceMs,
		};
	}

	async start(spec: JobStart): Promise<{ job: Job } | JobRefused> {
		if (this.closed) return { refused: "closed" };
		const { owner, run, conversation, workflow, command, folder } = spec;
		const { journal, markerName } = this.ports;
		const starting = this.starting.get(owner) ?? 0;
		const unended = this.of(owner).filter(({ job }) => job.state !== "ended").length;
		if (unended + starting >= this.caps.running) return { refused: "tooMany" };
		this.starting.set(owner, starting + 1);
		// Undone in `finally` unless held: kill, retire, release.
		let marker: string | undefined;
		let unheld: Launched | undefined;
		try {
			const id = this.ports.ids.newId();
			if (journal === undefined) marker = id;
			else {
				try {
					marker = await journal.reserve();
				} catch {
					return { refused: "journalFailed" };
				}
			}
			if (this.closed) return { refused: "closed" };
			const spool = new Spool(this.caps.outputBytes);
			const stamp: Held["stamp"] = {};
			const child = await (this.ports.launch ?? launch)({
				program: spec.program,
				args: spec.args,
				cwd: folder,
				env: markerName === undefined ? spec.env : { ...spec.env, [markerName]: marker },
				stdin: spec.stdin ?? "none",
				lifeline: true,
				sink: {
					push: (stream, bytes) => {
						if (bytes.length > 0) stamp.outputMs = this.ports.clock.nowMs();
						spool.push(stream, bytes);
					},
					finish: (stream) => spool.finish(stream),
				},
			});
			unheld = child;
			const { pid } = child;
			if (pid === undefined) {
				const exit = await child.exited;
				if ("unstarted" in exit && exit.unstarted === "uncontained") return { refused: "uncontained" };
				return { refused: "launchFailed", message: "unstarted" in exit ? exit.message : "" };
			}
			// Disposed while it launched.
			if (this.closed) return { refused: "closed" };
			const job: Recorded = {
				id,
				owner,
				...(run === undefined ? {} : { run }),
				...(conversation === undefined ? {} : { conversation }),
				...(workflow === undefined ? {} : { workflow }),
				command,
				folder,
				pid,
				startedMs: this.ports.clock.nowMs(),
				marker,
				state: "running",
				...(spec.stdin === undefined ? {} : { input: "open" as const }),
			};
			const kept = marker;
			const bound = journal?.bind(kept, pid).catch(() => {}) ?? Promise.resolve();
			const held: Held = {
				job,
				spool,
				child,
				stamp,
				done: child.exited.then(async (exit) => {
					job.end = job.state === "stopping" ? { how: "stopped" } : endOf(exit);
					job.state = "ended";
					if (job.input !== undefined) job.input = "closed";
					job.endedMs = this.ports.clock.nowMs();
					held.endedAt = this.ends++;
					// Begun before the report, done before the waits end.
					const retired = bound.then(() => journal?.retire(kept)).catch(() => {});
					const told = viewed(held);
					this.forget(owner);
					try {
						this.ports.ended?.(told);
					} catch {
						// A listener's failure ends no wait.
					}
					await retired;
				}),
			};
			this.held.set(job.id, held);
			marker = undefined;
			unheld = undefined;
			return { job: viewed(held) };
		} finally {
			if (unheld !== undefined) {
				unheld.signal("kill");
				await unheld.exited;
			}
			if (marker !== undefined) await journal?.retire(marker).catch(() => {});
			const left = (this.starting.get(owner) ?? 1) - 1;
			if (left > 0) this.starting.set(owner, left);
			else this.starting.delete(owner);
		}
	}

	get(id: string): Job | undefined {
		const held = this.held.get(id);
		return held === undefined ? undefined : viewed(held);
	}

	/** Start order. */
	list(owner: string): Job[] {
		return this.of(owner).map(viewed);
	}

	read(id: string, cursor: number, maxBytes: number): JobRead | undefined {
		const spool = this.held.get(id)?.spool;
		return spool === undefined
			? undefined
			: { ...spool.read(cursor, maxBytes), start: spool.start, end: spool.end };
	}

	output(id: string): JobOutput | undefined {
		const spool = this.held.get(id)?.spool;
		if (spool === undefined) return undefined;
		return {
			text: textOf(spool.read(spool.start, Number.MAX_SAFE_INTEGER)),
			droppedLines: spool.droppedLines,
			lines: spool.lines,
			bytes: spool.end,
		};
	}

	/** To its stdin. False once its input closed. */
	write(id: string, text: string): boolean | undefined {
		const held = this.held.get(id);
		if (held === undefined) return undefined;
		if (held.job.input !== "open") return false;
		if (held.child.write(text)) return true;
		held.job.input = "closed";
		return false;
	}

	/** Ends its input. */
	closeInput(id: string): void {
		const held = this.held.get(id);
		if (held?.job.input !== "open") return;
		held.child.closeInput();
		held.job.input = "closed";
	}

	/** Answers once it ended and `ended` was told. */
	async wait(id: string): Promise<Job | undefined> {
		const held = this.held.get(id);
		if (held === undefined) return undefined;
		await held.done;
		return viewed(held);
	}

	/** `term`, then `kill` after the grace period. Answers once it ended. */
	async stop(id: string): Promise<Job | undefined> {
		return this.stopped(id, this.caps.graceMs);
	}

	private async stopped(id: string, graceMs: number): Promise<Job | undefined> {
		const held = this.held.get(id);
		if (held === undefined) return undefined;
		if (held.job.state === "running") {
			held.job.state = "stopping";
			void stop(held.child, graceMs);
		}
		await held.done;
		return viewed(held);
	}

	async stopWhere(match: (job: Job) => boolean): Promise<Job[]> {
		const ids = [...this.held.values()]
			.filter((held) => held.job.state !== "ended" && match(viewed(held)))
			.map(({ job }) => job.id);
		const stopped = await Promise.all(ids.map((id) => this.stopped(id, this.caps.shutdownGraceMs)));
		return stopped.filter((job) => job !== undefined);
	}

	/** Stops every job; later starts are refused. */
	async dispose(): Promise<void> {
		this.closed = true;
		await this.stopWhere(() => true);
	}

	private of(owner: string): Held[] {
		return [...this.held.values()].filter(({ job }) => job.owner === owner);
	}

	/** Drops the owner's earliest-ended jobs past the cap. */
	private forget(owner: string): void {
		const ended = this.of(owner)
			.filter((held) => held.endedAt !== undefined)
			.sort((left, right) => (left.endedAt ?? 0) - (right.endedAt ?? 0));
		for (const { job } of ended.slice(0, Math.max(0, ended.length - this.caps.ended))) this.held.delete(job.id);
	}
}
