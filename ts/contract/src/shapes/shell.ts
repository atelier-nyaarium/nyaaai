// Commands and background jobs.

import { shapeSet, z } from "../shape";

////////////////////////////////
//  Shapes

const commandLine = z.string().min(1);

const folderPath = z.string().min(1);

const jobId = z.string().min(1);

/** How a command's run ended. */
export const CommandEnd = z.enum(["exited", "signaled", "timedOut", "cancelled"]);
export type CommandEnd = z.infer<typeof CommandEnd>;

/** How a job ended. */
export const JobEndKind = z.enum(["exited", "signaled", "stopped", "lost"]);
export type JobEndKind = z.infer<typeof JobEndKind>;

export const JobStateKind = z.enum(["running", "stopping", "ended"]);
export type JobStateKind = z.infer<typeof JobStateKind>;

export const RunCommandInput = z.object({
	command: commandLine,
	cwd: folderPath.exactOptional(),
	/** Whole seconds. */
	timeout: z.int().min(1).exactOptional(),
});
export type RunCommandInput = z.infer<typeof RunCommandInput>;

/** `output` is the head when cut; `omitted` bytes sit before `tail`. */
export const RunCommandOutput = z.object({
	end: CommandEnd,
	code: z.int().exactOptional(),
	/** Its number. */
	signal: z.int().exactOptional(),
	output: z.string(),
	omitted: z.int().min(1).exactOptional(),
	tail: z.string().exactOptional(),
	/** Tracked files seen to change. */
	changed: z.array(z.string()).exactOptional(),
	/** The tracked files could not be read. */
	status: z.literal("unread").exactOptional(),
});
export type RunCommandOutput = z.infer<typeof RunCommandOutput>;

export const StartJobInput = z.object({ command: commandLine, cwd: folderPath.exactOptional() });
export type StartJobInput = z.infer<typeof StartJobInput>;

export const StartJobOutput = z.object({ job: z.string() });
export type StartJobOutput = z.infer<typeof StartJobOutput>;

export const ReadJobInput = z.object({
	job: jobId,
	/** Byte offset. */
	cursor: z.int().min(0).exactOptional(),
});
export type ReadJobInput = z.infer<typeof ReadJobInput>;

export const ReadJobOutput = z.object({
	state: JobStateKind,
	end: JobEndKind.exactOptional(),
	code: z.int().exactOptional(),
	signal: z.int().exactOptional(),
	output: z.string(),
	next: z.int().min(0),
	/** Bytes lost between `cursor` and `output`. */
	dropped: z.int().min(1).exactOptional(),
	/** Bytes wait past `next`. */
	more: z.literal(true).exactOptional(),
});
export type ReadJobOutput = z.infer<typeof ReadJobOutput>;

export const StopJobInput = z.object({ job: jobId });
export type StopJobInput = z.infer<typeof StopJobInput>;

export const StopJobOutput = z.object({
	end: JobEndKind,
	code: z.int().exactOptional(),
	signal: z.int().exactOptional(),
});
export type StopJobOutput = z.infer<typeof StopJobOutput>;

export const ListJobsInput = z.object({});
export type ListJobsInput = z.infer<typeof ListJobsInput>;

export const ListedJob = z.object({
	job: z.string(),
	command: z.string(),
	cwd: z.string(),
	state: JobStateKind,
	end: JobEndKind.exactOptional(),
	code: z.int().exactOptional(),
	signal: z.int().exactOptional(),
});
export type ListedJob = z.infer<typeof ListedJob>;

export const ListJobsOutput = z.object({ jobs: z.array(ListedJob) });
export type ListJobsOutput = z.infer<typeof ListJobsOutput>;

export const shellSet = shapeSet("shell", {
	CommandEnd,
	JobEndKind,
	JobStateKind,
	RunCommandInput,
	RunCommandOutput,
	StartJobInput,
	StartJobOutput,
	ReadJobInput,
	ReadJobOutput,
	StopJobInput,
	StopJobOutput,
	ListJobsInput,
	ListedJob,
	ListJobsOutput,
});
