// What each CLI's sessions answer.

import { constants } from "node:fs";
import { access, mkdtemp, readdir, stat } from "node:fs/promises";
import path from "node:path";
import { randomIds } from "@nyaaai/contract/id";
import { parseJson } from "@nyaaai/contract/json";
import type { Handoff, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import type {
	CliName,
	Command,
	InstalledCli,
	SessionInfo,
	SessionRead,
	SessionRefused,
	StoreLoad,
} from "@nyaaai/contract/shapes/sessions";
import { systemClock } from "@nyaaai/contract/time";
import { versionIn } from "./claude/cliVersion";
import { sessionLines } from "./claude/sessionFile";
import { type CliRan, type CliRunOptions, type Env, runCli, saidBy, writePrivate } from "./cliRun";

////////////////////////////////
//  Interfaces & Types

export interface SessionContext {
	home: string;
	env: Env;
	programs: Partial<Record<CliName, string>>;
	/** Each CLI run's; its own when absent. */
	timeoutMs?: number;
	signal?: AbortSignal;
	secrets: readonly string[];
}

/** Refusals are thrown as `Refusal`. */
export interface CliSessions {
	cli: CliName;
	name: string;
	command: string;
	/** Below home, after PATH. */
	ownFolder?: string;
	provenVersions: readonly string[];
	/** In any order. */
	list: (where: { folder?: string }, context: SessionContext) => Promise<SessionInfo[]>;
	find: (id: string, context: SessionContext) => Promise<SessionInfo | undefined>;
	read: (source: { id: string } | { file: string }, context: SessionContext) => Promise<SessionRead>;
	/** Answers the new id; the folder exists. */
	write: (
		handoff: Handoff,
		target: { program: string; folder: string; model?: string },
		context: SessionContext,
	) => Promise<string>;
	open: (session: { id: string; folder: string; model?: string }, program: string) => Command;
	/** The versions a move is proven on. */
	movedVersions: readonly string[];
	/** Moves a closed session to another folder, whole and under its id. The folder exists. */
	move: (session: { id: string; folder: string; program: string }, context: SessionContext) => Promise<void>;
	/** What its own record says of a session's load. */
	load: (id: string, context: SessionContext) => Promise<StoreLoad>;
	/** The versions a compaction is proven on. */
	compactedVersions: readonly string[];
	/**
	 * Compacts a closed session: a summary stands for what is above the newest turns that fit `keepBytes`.
	 * Answers the id it then has.
	 */
	compact: (session: { id: string; program: string; keepBytes: number }, context: SessionContext) => Promise<string>;
}

type Run = Pick<CliRunOptions, "program" | "args"> & Partial<Pick<CliRunOptions, "cwd" | "text">>;

export class Refusal extends Error {
	readonly refused: SessionRefused;

	constructor(reason: SessionRefused["reason"], detail: string, more: Pick<SessionRefused, "cut"> = {}) {
		super(detail);
		this.refused = { ok: false, reason, detail, ...more };
	}
}

////////////////////////////////
//  Constants

const CLI_WAIT_MS = 120_000;
const KEPT = "nyaaai-kept-";

/** For a seed. */
export const PORTS = { ids: randomIds, clock: systemClock };

////////////////////////////////
//  Functions & Helpers

/** Both that resume find a session from its folder. */
export const resumed: CliSessions["open"] = ({ id, folder, model }, program) => ({
	program,
	args: ["--resume", id, ...(model === undefined ? [] : ["--model", model])],
	cwd: folder,
});

/** A file's time, in whole milliseconds. */
export async function fileTime(file: string): Promise<number | undefined> {
	const held = await stat(file).catch(() => undefined);
	return held?.isFile() ? Math.floor(held.mtimeMs) : undefined;
}

/** A store may not exist. */
export const namesIn = (folder: string): Promise<string[]> => readdir(folder).catch(() => []);

export async function namedFile(file: string): Promise<string> {
	if ((await fileTime(file)) === undefined) throw new Refusal("not_found", `There is no file ${file}.`);
	return file;
}

/** Text nothing else holds any more, in a private file that stays. Answers its path. */
export async function keptText(name: string, text: string, { env }: SessionContext): Promise<string> {
	const folder = await mkdtemp(path.join(env["TMPDIR"] ?? env["TEMP"] ?? "/tmp", KEPT));
	const file = path.join(folder, name);
	await writePrivate(file, text);
	return file;
}

export const unknownSession = ({ name }: CliSessions, id: string): Refusal =>
	new Refusal("not_found", `${name} has no session ${id}.`);

/** The CLI was asked for a summary and answered none. */
export const noSummary = ({ name }: CliSessions): Refusal =>
	new Refusal("cannot_compact", `${name} failed to produce a summary.`, { cut: "compact_failed" });

/** Everything in the session would be kept. */
export const tooShort = (id: string): Refusal =>
	new Refusal("cannot_compact", `Session ${id} is too short to compact.`, { cut: "nothing_above" });

async function isProgram(file: string): Promise<boolean> {
	if ((await fileTime(file)) === undefined) return false;
	return access(file, constants.X_OK).then(
		() => true,
		() => false,
	);
}

export async function programOf(sessions: CliSessions, context: SessionContext): Promise<string | undefined> {
	const given = context.programs[sessions.cli];
	if (given !== undefined) return given;
	const folders = (context.env["PATH"] ?? "").split(path.delimiter).filter((folder) => path.isAbsolute(folder));
	if (sessions.ownFolder !== undefined) folders.push(path.join(context.home, sessions.ownFolder));
	for (const folder of folders) {
		const file = path.join(folder, sessions.command);
		if (await isProgram(file)) return file;
	}
	return undefined;
}

const runFor = (context: SessionContext, run: Run): Promise<CliRan> =>
	runCli({
		cwd: context.home,
		env: context.env,
		timeoutMs: context.timeoutMs ?? CLI_WAIT_MS,
		...(context.signal ? { signal: context.signal } : {}),
		...run,
	});

export async function installedCli(sessions: CliSessions, context: SessionContext): Promise<InstalledCli | undefined> {
	const { cli, provenVersions } = sessions;
	const program = await programOf(sessions, context);
	if (program === undefined) return undefined;
	const ran = await runFor(context, { program, args: () => ["--version"] });
	if (!ran.ok) return undefined;
	const version = versionIn(ran.out);
	if (version === undefined) return { cli, program, proven: false };
	return { cli, program, version, proven: provenVersions.includes(version) };
}

export const notInstalled = ({ name }: CliSessions): Refusal =>
	new Refusal("not_installed", `${name} is not installed.`);

export async function neededCli(sessions: CliSessions, context: SessionContext): Promise<InstalledCli> {
	const found = await installedCli(sessions, context);
	if (!found) throw notInstalled(sessions);
	return found;
}

/** What a run that must succeed printed. */
export async function printedBy(sessions: CliSessions, context: SessionContext, run: Run): Promise<string> {
	const ran = await runFor(context, run);
	if (!ran.ok) throw new Refusal("cli_refused", `${sessions.name} refused: ${saidBy(ran, context.secrets)}`);
	return ran.out;
}

/** A session file's rows, seen as they pass. */
export async function* seenLines(
	file: string,
	context: SessionContext,
	see?: (row: unknown) => void,
): AsyncGenerator<string> {
	for await (const line of sessionLines(file)) {
		context.signal?.throwIfAborted();
		see?.(parseJson(line));
		yield line;
	}
}

export function readAs(made: HandoffMade | HandoffRefused, folder: string | undefined): SessionRead {
	if (!made.ok) throw new Refusal(made.reason === "unreadable_rows" ? "damaged" : made.reason, made.detail);
	return { ...made, ...(folder === undefined ? {} : { folder }) };
}
