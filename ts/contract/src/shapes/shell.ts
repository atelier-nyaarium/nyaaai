// Commands as jobs.

import { shapeSet, z } from "../shape";
import { GrepMode } from "./files";

////////////////////////////////
//  Shapes

const commandLine = z.string().min(1);

const folderPath = z.string().min(1);

const jobId = z.string().min(1);

/** Whole seconds. */
const waitSeconds = z.int().min(0);

/** How a job ended. */
export const JobEndKind = z.enum(["exited", "signaled", "stopped", "lost"]);
export type JobEndKind = z.infer<typeof JobEndKind>;

export const JobStateKind = z.enum(["running", "stopping", "ended"]);
export type JobStateKind = z.infer<typeof JobStateKind>;

/** Every job answer starts with these. */
const status = {
	job: jobId,
	state: JobStateKind,
	end: JobEndKind.exactOptional(),
	code: z.int().exactOptional(),
	/** Its number. */
	signal: z.int().exactOptional(),
	/** Whole seconds it ran. */
	seconds: z.int().min(0),
	/** Whole seconds since its last output. Only while it runs. */
	quiet: z.int().min(0).exactOptional(),
	/** Of output so far, an unfinished last line counted. */
	lines: z.int().min(0),
	bytes: z.int().min(0),
};

export const JobStatus = z.object(status);
export type JobStatus = z.infer<typeof JobStatus>;

/** First and last line shown. Nothing shown: `to` = `from - 1`. */
export const ShownLines = z.object({ from: z.int(), to: z.int() });
export type ShownLines = z.infer<typeof ShownLines>;

/** What an answer shows of the output. */
const shownOutput = {
	shown: ShownLines,
	/** Lines the output cap dropped from the start. */
	dropped: z.int().min(1).exactOptional(),
};

/** What a call that ran the command saw change. */
const drift = {
	/** Tracked files seen to change. */
	changed: z.array(z.string()).exactOptional(),
	status: z.literal("unread").exactOptional(),
};

export const RunCommandInput = z.object({
	command: commandLine,
	cwd: folderPath.exactOptional(),
	wait: waitSeconds.exactOptional(),
	interactive: z.literal(true).exactOptional(),
});
export type RunCommandInput = z.infer<typeof RunCommandInput>;

/** `output` is the last lines that fit. */
export const RunCommandOutput = z.object({ ...status, output: z.string(), ...shownOutput, ...drift });
export type RunCommandOutput = z.infer<typeof RunCommandOutput>;

export const ReadJobInput = z.object({
	job: jobId,
	/** One-based line. */
	offset: z.int().min(1).exactOptional(),
	limit: z.int().min(1).exactOptional(),
	pattern: z.string().min(1).max(2000).exactOptional(),
	mode: GrepMode.exactOptional(),
	wait: waitSeconds.exactOptional(),
});
export type ReadJobInput = z.infer<typeof ReadJobInput>;

export const ReadJobOutput = z.object({
	...status,
	/** Number, tab, line. */
	text: z.string(),
	...shownOutput,
	/** Lines `pattern` matched, shown or not. */
	matches: z.int().min(0).exactOptional(),
	/** A long line was searched in part. */
	scanIncomplete: z.literal(true).exactOptional(),
});
export type ReadJobOutput = z.infer<typeof ReadJobOutput>;

export const WriteJobInput = z.object({
	job: jobId,
	text: z.string().min(1).exactOptional(),
	end: z.literal(true).exactOptional(),
	wait: waitSeconds.exactOptional(),
});
export type WriteJobInput = z.infer<typeof WriteJobInput>;

/** `output` is what came after the write. */
export const WriteJobOutput = z.object({ ...status, output: z.string(), ...shownOutput, ...drift });
export type WriteJobOutput = z.infer<typeof WriteJobOutput>;

export const StopJobInput = z.object({ job: jobId });
export type StopJobInput = z.infer<typeof StopJobInput>;

export const ListJobsInput = z.object({});
export type ListJobsInput = z.infer<typeof ListJobsInput>;

export const ListedJob = z.object({
	...status,
	command: z.string(),
	/** From the root. */
	cwd: z.string(),
	/** Its stdin takes `write_job`. */
	interactive: z.literal(true).exactOptional(),
});
export type ListedJob = z.infer<typeof ListedJob>;

export const ListJobsOutput = z.object({ jobs: z.array(ListedJob) });
export type ListJobsOutput = z.infer<typeof ListJobsOutput>;

export const shellSet = shapeSet("shell", {
	JobEndKind,
	JobStateKind,
	JobStatus,
	ShownLines,
	RunCommandInput,
	RunCommandOutput,
	ReadJobInput,
	ReadJobOutput,
	WriteJobInput,
	WriteJobOutput,
	StopJobInput,
	ListJobsInput,
	ListedJob,
	ListJobsOutput,
});
