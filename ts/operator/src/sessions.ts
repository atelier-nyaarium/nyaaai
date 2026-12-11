// The sessions of the agent CLIs on this machine.

import { realpath, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { compareText } from "@nyaaai/contract/order";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import type {
	CliName,
	InstalledCli,
	ModelWindow,
	SessionInfo,
	SessionLoad,
	SessionMessage,
	SessionRead,
	SessionRefused,
	SessionWritten,
} from "@nyaaai/contract/shapes/sessions";
import { type CompactTarget, claudeMessages, claudeSessions, compactClaude } from "./claude/sessions";
import type { Env } from "./cliRun";
import { type CliSessions, installedCli, neededCli, Refusal, type SessionContext } from "./cliSessions";
import { codexSessions } from "./codex/sessions";
import { copilotSessions } from "./copilot/sessions";
import { openCodeSessions } from "./opencode/sessions";
import { isLoaded, keepBytesOf, loadOf } from "./sessionLoad";

export type { CompactTarget } from "./claude/sessions";

////////////////////////////////
//  Interfaces & Types

export interface SessionOptions {
	/** The person's own when absent. */
	home?: string;
	/** This process's own when absent. */
	env?: Env;
	/** In place of those on PATH. */
	programs?: Partial<Record<CliName, string>>;
	signal?: AbortSignal;
	/** For each run of a CLI. */
	timeoutMs?: number;
	/** Scrubbed from what is read. */
	secrets?: readonly string[];
	/** The host's windows, ahead of a CLI's own. */
	windows?: readonly ModelWindow[];
}

/** A file holds what the CLI keeps; OpenCode's is an export. */
export type SessionSource = { cli: CliName; id: string } | { cli: CliName; file: string };

export interface SessionTarget {
	cli: CliName;
	folder: string;
	/** `provider/model` for OpenCode. */
	model?: string;
}

////////////////////////////////
//  Constants

export const CLIS: Readonly<Record<CliName, CliSessions>> = {
	claude: claudeSessions,
	opencode: openCodeSessions,
	copilot: copilotSessions,
	codex: codexSessions,
};

////////////////////////////////
//  Functions & Helpers

function contextOf(options: SessionOptions): SessionContext {
	const env = options.env ?? process.env;
	const home = options.home ?? env["HOME"] ?? homedir();
	return {
		home,
		env: { ...env, HOME: home },
		programs: options.programs ?? {},
		secrets: options.secrets ?? [],
		...(options.timeoutMs === undefined ? {} : { timeoutMs: options.timeoutMs }),
		...(options.signal ? { signal: options.signal } : {}),
	};
}

async function answered<T>(
	options: SessionOptions,
	run: (context: SessionContext) => Promise<T>,
): Promise<T | SessionRefused> {
	try {
		return await run(contextOf(options));
	} catch (error) {
		if (error instanceof Refusal) return error.refused;
		if (options.signal?.aborted) return { ok: false, reason: "cancelled", detail: "It was cancelled." };
		return { ok: false, reason: "failed", detail: error instanceof Error ? error.message : "It failed." };
	}
}

function claudeOnly(cli: CliName): void {
	if (cli !== "claude") throw new Refusal("not_supported", `${CLIS[cli].name} has no such call.`);
}

/** The installed CLI, on a version the act is proven on. */
async function proven(
	sessions: CliSessions,
	act: "move" | "compaction",
	context: SessionContext,
): Promise<InstalledCli> {
	const found = await neededCli(sessions, context);
	const { version } = found;
	const on = act === "move" ? sessions.movedVersions : sessions.compactedVersions;
	if (version === undefined || !on.includes(version)) {
		const versions = on.join(", ");
		const held = version ?? "of an unknown version";
		throw new Refusal("unproven_version", `A ${act} is not proven on ${sessions.name} ${held}; ${versions} is.`);
	}
	return found;
}

async function existing(folder: string): Promise<string> {
	const held = await realpath(folder).catch(() => undefined);
	if (held === undefined || !(await stat(held)).isDirectory())
		throw new Refusal("not_found", `There is no folder ${folder}.`);
	return held;
}

/** Those that answer their version. */
export async function installedClis(options: SessionOptions = {}): Promise<InstalledCli[]> {
	const context = contextOf(options);
	const asked = Object.values(CLIS).map((sessions) => installedCli(sessions, context).catch(() => undefined));
	return (await Promise.all(asked)).filter((found) => found !== undefined);
}

/** Newest first; a CLI that cannot answer lists none. */
export async function listSessions(
	where: { cli?: CliName; folder?: string } = {},
	options: SessionOptions = {},
): Promise<SessionInfo[]> {
	const context = contextOf(options);
	const { cli, folder } = where;
	const inside = folder === undefined ? {} : { folder: await realpath(folder).catch(() => folder) };
	const asked = cli === undefined ? Object.values(CLIS) : [CLIS[cli]];
	const lists = await Promise.all(asked.map((sessions) => sessions.list(inside, context).catch(() => [])));
	return lists.flat().sort((a, b) => b.updatedAt - a.updatedAt || compareText(a.id, b.id));
}

export async function findSession(
	cli: CliName,
	id: string,
	options: SessionOptions = {},
): Promise<SessionInfo | undefined> {
	return CLIS[cli].find(id, contextOf(options)).catch(() => undefined);
}

export function readSession(
	source: SessionSource,
	options: SessionOptions = {},
): Promise<SessionRead | SessionRefused> {
	return answered(options, (context) => CLIS[source.cli].read(source, context));
}

/** Only for a version it is proven on. */
export function writeSession(
	handoff: Handoff,
	target: SessionTarget,
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused> {
	return answered(options, async (context): Promise<SessionWritten> => {
		const { cli, model } = target;
		const sessions = CLIS[cli];
		const chosen = model === undefined ? {} : { model };
		const { program, version = "of an unknown version", proven } = await neededCli(sessions, context);
		if (!proven) {
			const versions = sessions.provenVersions.join(", ");
			throw new Refusal("unproven_version", `${sessions.name} ${version} is not proven; ${versions} is.`);
		}
		const folder = await existing(target.folder);
		const id = await sessions.write(handoff, { program, folder, ...chosen }, context);
		return { ok: true, cli, id, folder, open: sessions.open({ id, folder, ...chosen }, program) };
	});
}

/**
 * A session in another folder, whole and under its id; the caller closes it first. Only for a version a move is
 * proven on.
 */
export function moveSession(
	cli: CliName,
	id: string,
	folder: string,
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused> {
	return answered(options, async (context): Promise<SessionWritten> => {
		const sessions = CLIS[cli];
		const { program } = await proven(sessions, "move", context);
		const to = await existing(folder);
		await sessions.move({ id, folder: to, program }, context);
		return { ok: true, cli, id, folder: to, open: sessions.open({ id, folder: to }, program) };
	});
}

/**
 * A new session written from another's handoff, in any CLI. Stays in its folder unless the target names one. A
 * refusal to write carries the handoff.
 */
export async function convertSession(
	source: SessionSource,
	target: Omit<SessionTarget, "folder"> & { folder?: string },
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused> {
	const read = await readSession(source, options);
	if (!read.ok) return read;
	const { handoff } = read;
	const folder = target.folder ?? read.folder;
	if (folder === undefined) {
		return { ok: false, reason: "no_known_place", detail: "The session names no folder.", handoff };
	}
	const written = await writeSession(handoff, { ...target, folder }, options);
	return written.ok ? written : { ...written, handoff };
}

/** The person's, since the last compaction; newest first. */
export function sessionMessages(
	cli: CliName,
	id: string,
	options: SessionOptions = {},
): Promise<{ ok: true; messages: SessionMessage[] } | SessionRefused> {
	return answered(options, async (context) => {
		claudeOnly(cli);
		return { ok: true as const, messages: await claudeMessages(id, context) };
	});
}

/** What a session's last request put in its model's window. An estimate where its CLI recorded no count. */
export function sessionLoad(
	cli: CliName,
	id: string,
	options: SessionOptions = {},
): Promise<SessionLoad | SessionRefused> {
	return answered(options, async (context): Promise<SessionLoad> => {
		const held = await CLIS[cli].load(id, context);
		return { ok: true, cli, id, ...loadOf(held, options.windows) };
	});
}

/**
 * A closed session compacted: a summary stands for what is above the newest turns that fit a tenth of its window.
 * The caller stops it between turns first. OpenCode's and Copilot's keep their id. Claude Code's and Codex's are
 * a new session, and the old one stays. Only for a version the compaction is proven on.
 */
export function compactSession(
	cli: CliName,
	id: string,
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused> {
	return answered(options, async (context): Promise<SessionWritten> => {
		const sessions = CLIS[cli];
		const { program } = await proven(sessions, "compaction", context);
		const { window } = loadOf(await sessions.load(id, context), options.windows);
		const now = await sessions.compact({ id, program, keepBytes: keepBytesOf(window) }, context);
		const folder = (await sessions.find(now, context))?.folder ?? context.home;
		return { ok: true, cli, id: now, folder, open: sessions.open({ id: now, folder }, program) };
	});
}

/** `compactSession` for a session at four fifths of its window. Undefined below that: nothing was done. */
export async function compactIfLoaded(
	cli: CliName,
	id: string,
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused | undefined> {
	const load = await sessionLoad(cli, id, options);
	if (!load.ok) return load;
	return isLoaded(load) ? compactSession(cli, id, options) : undefined;
}

/** Claude Code only. The caller stops the session between turns first; its file stays. */
export function compactAbove(
	target: CompactTarget,
	options: SessionOptions = {},
): Promise<SessionWritten | SessionRefused> {
	return answered(options, (context) => compactClaude(target, context));
}
