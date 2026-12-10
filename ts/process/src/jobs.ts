// Background commands a host owns.

import type { Ids } from "@nyaaai/contract/id";
import type { Clock } from "@nyaaai/contract/time";
import { type Exit, type Launched, type LaunchSpec, launch, stop } from "./spawn";
import { Spool, type SpoolRead } from "./spool";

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
	graceMs?: number;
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
	launch?: (spec: LaunchSpec) => Launched;
	/** Told once per job; never awaited. */
	ended?: (job: Job) => void;
}

interface Held {
	job: Job;
	spool: Spool;
	child: Launched;
	/** Settles once the end is recorded. */
	done: Promise<void>;
	/** Order of ending. */
	endedAt?: number;
}

////////////////////////////////
//  Constants

export const JOB_CAPS: Required<JobCaps> = {
	outputBytes: 1024 * 1024,
	running: 8,
	ended: 32,
	graceMs: 5_000,
};

////////////////////////////////
//  Functions & Helpers

function endOf(exit: Exit): JobEnd {
	if ("unstarted" in exit) return { how: "lost" };
	return exit.signal === null ? { how: "exited", code: exit.code } : { how: "signaled", signal: exit.signal };
}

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
		let marker: string | undefined;
		try {
			if (journal === undefined) marker = this.ports.ids.newId();
			else {
				try {
					marker = await journal.reserve();
				} catch {
					return { refused: "journalFailed" };
				}
			}
			if (this.closed) return { refused: "closed" };
			const spool = new Spool(this.caps.outputBytes);
			const child = (this.ports.launch ?? launch)({
				program: spec.program,
				args: spec.args,
				cwd: folder,
				env: markerName === undefined ? spec.env : { ...spec.env, [markerName]: marker },
				stdin: "none",
				lifeline: true,
				sink: spool,
			});
			const { pid } = child;
			if (pid === undefined) {
				const exit = await child.exited;
				if ("unstarted" in exit && exit.unstarted === "uncontained") return { refused: "uncontained" };
				return { refused: "launchFailed", message: "unstarted" in exit ? exit.message : "" };
			}
			const job: Job = {
				id: this.ports.ids.newId(),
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
			};
			const kept = marker;
			const bound = journal?.bind(kept, pid).catch(() => {}) ?? Promise.resolve();
			const held: Held = {
				job,
				spool,
				child,
				done: child.exited.then((exit) => {
					job.end = job.state === "stopping" ? { how: "stopped" } : endOf(exit);
					job.state = "ended";
					job.endedMs = this.ports.clock.nowMs();
					held.endedAt = this.ends++;
					void bound.then(() => journal?.retire(kept)).catch(() => {});
					this.forget(owner);
					this.ports.ended?.({ ...job });
				}),
			};
			this.held.set(job.id, held);
			marker = undefined;
			return { job: { ...job } };
		} finally {
			const left = (this.starting.get(owner) ?? 1) - 1;
			if (left > 0) this.starting.set(owner, left);
			else this.starting.delete(owner);
			if (marker !== undefined) void journal?.retire(marker).catch(() => {});
		}
	}

	get(id: string): Job | undefined {
		const held = this.held.get(id);
		return held === undefined ? undefined : { ...held.job };
	}

	/** Start order. */
	list(owner: string): Job[] {
		return this.of(owner).map(({ job }) => ({ ...job }));
	}

	read(id: string, cursor: number, maxBytes: number): JobRead | undefined {
		const spool = this.held.get(id)?.spool;
		return spool === undefined
			? undefined
			: { ...spool.read(cursor, maxBytes), start: spool.start, end: spool.end };
	}

	/** `term`, then `kill` after the grace period. Answers once it ended. */
	async stop(id: string): Promise<Job | undefined> {
		const held = this.held.get(id);
		if (held === undefined) return undefined;
		if (held.job.state === "running") {
			held.job.state = "stopping";
			void stop(held.child, this.caps.graceMs);
		}
		await held.done;
		return { ...held.job };
	}

	async stopWhere(match: (job: Job) => boolean): Promise<Job[]> {
		const ids = [...this.held.values()]
			.filter(({ job }) => job.state !== "ended" && match(job))
			.map(({ job }) => job.id);
		const stopped = await Promise.all(ids.map((id) => this.stop(id)));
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
