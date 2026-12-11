// Claude Code's session store.

import { lstat, mkdir, open, rename, rm, stat, utimes } from "node:fs/promises";
import path from "node:path";
import { compareText } from "@nyaaai/contract/order";
import type { CutRefused } from "@nyaaai/contract/shapes/sessionCut";
import type { SessionInfo, SessionMessage, SessionWritten } from "@nyaaai/contract/shapes/sessions";
import { headOf } from "@nyaaai/contract/text";
import { writePrivate } from "../cliRun";
import {
	type CliSessions,
	fileTime,
	namedFile,
	namesIn,
	neededCli,
	PORTS,
	Refusal,
	readAs,
	resumed,
	type SessionContext,
	seenLines,
	unknownSession,
} from "../cliSessions";
import { rowOf, textAt } from "../handoffReader";
import { claudeRowLoad, NO_LOAD } from "../sessionLoad";
import { runCompact } from "./compactRun";
import { handoffOfClaude, personText } from "./handoff";
import { CLAUDE_SEED_VERSIONS, claudeSeed, claudeSessionPlace } from "./seed";
import { CUT_CLI_VERSIONS, cutSession, indexSession, pickBySize, refoldered } from "./sessionCut";
import { fileCutPorts, linesOf, sessionLines, writeLines } from "./sessionFile";
import { isFileName, parseRow } from "./sessionRow";
import { type ClonePorts, summarizeAbove } from "./sessionSummary";

////////////////////////////////
//  Interfaces & Types

export interface CompactTarget {
	id: string;
	messageId: string;
	/** Writes the summary. */
	model?: string;
}

interface HeldFile {
	file: string;
	updatedAt: number;
}

////////////////////////////////
//  Constants

/** A whole session was moved on these by hand. */
const CLAUDE_MOVE_VERSIONS: readonly string[] = ["2.1.345"];

const ROWS = ".jsonl";
/** Ends the name a moved file is written under; no listing takes it for a session. */
const MOVING = ".moving";
/** Subagent transcripts of older versions. */
const SUBAGENT = "agent-";
const HEAD_BYTES = 1 << 14;
/** The CLI keeps the title near the end. */
const TAIL_BYTES = 1 << 16;
const START_CHARS = 200;

////////////////////////////////
//  Functions & Helpers

const projectsOf = ({ env, home }: SessionContext): string =>
	path.join(env["CLAUDE_CONFIG_DIR"] ?? path.join(home, ".claude"), "projects");

const isThere = async (at: string): Promise<boolean> => (await lstat(at).catch(() => undefined)) !== undefined;

async function* refolderedLines(lines: AsyncIterable<string>, folder: string): AsyncGenerator<string> {
	for await (const line of lines) yield refoldered(line, folder);
}

async function timed(file: string): Promise<HeldFile[]> {
	const updatedAt = await fileTime(file);
	return updatedAt === undefined ? [] : [{ file, updatedAt }];
}

/** The greater path breaks a tie. */
const newestFirst = (a: HeldFile, b: HeldFile): number => b.updatedAt - a.updatedAt || compareText(b.file, a.file);

/** A session continued elsewhere has two files. */
async function newestOf(id: string, context: SessionContext): Promise<HeldFile | undefined> {
	if (!isFileName(id)) return undefined;
	const projects = projectsOf(context);
	const found: HeldFile[] = [];
	for (const project of await namesIn(projects))
		found.push(...(await timed(path.join(projects, project, id + ROWS))));
	return found.sort(newestFirst)[0];
}

async function fileOf(id: string, context: SessionContext): Promise<string> {
	const newest = await newestOf(id, context);
	if (!newest) throw unknownSession(claudeSessions, id);
	return newest.file;
}

/** A session continued elsewhere names both folders; its file stands in one's place. */
async function folderOf(file: string): Promise<string | undefined> {
	const project = path.basename(path.dirname(file));
	let began: string | undefined;
	for await (const line of sessionLines(file, HEAD_BYTES)) {
		const folder = textAt(parseRow(line), "cwd");
		if (folder === undefined) continue;
		const place = claudeSessionPlace(folder, "any");
		if (place === undefined || path.dirname(place) === project) return folder;
		began ??= folder;
	}
	return began;
}

async function titleOf(file: string): Promise<string | undefined> {
	const held = await open(file, "r");
	try {
		const { size } = await held.stat();
		const bytes = new Uint8Array(Math.min(size, TAIL_BYTES));
		await held.read(bytes, 0, bytes.length, size - bytes.length);
		const titles: Record<string, string> = {};
		for (const line of linesOf(bytes)) {
			const row = line.includes('-title"') ? parseRow(line) : null;
			if (row?.["type"] === "custom-title") titles["custom"] = textAt(row, "customTitle") ?? "";
			if (row?.["type"] === "ai-title") titles["ai"] = textAt(row, "aiTitle") ?? "";
		}
		return titles["custom"] || titles["ai"] || undefined;
	} finally {
		await held.close();
	}
}

async function infoOf({ file, updatedAt }: HeldFile): Promise<SessionInfo> {
	const [folder, title] = [await folderOf(file), await titleOf(file)];
	return {
		cli: "claude",
		id: path.basename(file, ROWS),
		...(folder === undefined ? {} : { folder }),
		...(title === undefined ? {} : { title }),
		updatedAt,
	};
}

export const claudeSessions: CliSessions = {
	cli: "claude",
	name: "Claude Code",
	command: "claude",
	provenVersions: CLAUDE_SEED_VERSIONS,
	async list({ folder }, context) {
		const projects = projectsOf(context);
		const place = folder === undefined ? undefined : claudeSessionPlace(folder, "any");
		const newest = new Map<string, HeldFile>();
		for (const project of place === undefined ? await namesIn(projects) : [path.dirname(place)]) {
			for (const name of await namesIn(path.join(projects, project))) {
				if (!name.endsWith(ROWS) || name.startsWith(SUBAGENT)) continue;
				const [held] = await timed(path.join(projects, project, name));
				const known = newest.get(name);
				if (held && (!known || newestFirst(held, known) < 0)) newest.set(name, held);
			}
		}
		const infos: SessionInfo[] = [];
		for (const held of newest.values()) {
			context.signal?.throwIfAborted();
			// It may be gone by now.
			const info = await infoOf(held).catch(() => undefined);
			if (info && (folder === undefined || info.folder === folder)) infos.push(info);
		}
		return infos;
	},
	async find(id, context) {
		const newest = await newestOf(id, context);
		return newest && infoOf(newest);
	},
	async read(source, context) {
		const file = "file" in source ? await namedFile(source.file) : await fileOf(source.id, context);
		const made = await handoffOfClaude(seenLines(file, context), { path: file });
		return readAs(made, await folderOf(file));
	},
	async write(handoff, { folder }, context) {
		const { sessionId: id, text } = claudeSeed(handoff, { ...PORTS, folder });
		const place = claudeSessionPlace(folder, id);
		if (place === undefined) throw new Refusal("no_known_place", `Claude Code has no known place for ${folder}.`);
		const file = path.join(projectsOf(context), place);
		await mkdir(path.dirname(file), { recursive: true, mode: 0o700 });
		await writePrivate(file, text, context.signal);
		return id;
	},
	open: resumed,
	movedVersions: CLAUDE_MOVE_VERSIONS,
	async move({ id, folder }, context) {
		const from = await fileOf(id, context);
		const place = claudeSessionPlace(folder, id);
		if (place === undefined) throw new Refusal("no_known_place", `Claude Code has no known place for ${folder}.`);
		const to = path.join(projectsOf(context), place);
		const [beside, besideTo] = [from.slice(0, -ROWS.length), to.slice(0, -ROWS.length)];
		// What the session's agents wrote is in a folder beside its file.
		const carried = to !== from && (await stat(beside).catch(() => undefined))?.isDirectory() === true;
		if (to !== from && ((await isThere(to)) || (carried && (await isThere(besideTo)))))
			throw new Refusal("failed", `${folder} already holds session ${id}.`);
		const { atime, mtime, mode } = await stat(from);
		const temp = `${to}${MOVING}`;
		await mkdir(path.dirname(to), { recursive: true, mode: 0o700 });
		const file = await open(temp, "w", mode & 0o777);
		try {
			await writeLines(file, refolderedLines(seenLines(from, context), folder));
			await file.close();
			// A list orders by it.
			await utimes(temp, atime, mtime);
			await rename(temp, to);
		} catch (error) {
			await file.close().catch(() => {});
			await rm(temp, { force: true });
			throw error;
		}
		if (to === from) return;
		if (carried) await rename(beside, besideTo);
		await rm(from);
	},
	compactedVersions: CUT_CLI_VERSIONS,
	// Its own `/compact` writes the summary. The cut is a new session, and the old file stays.
	async compact({ id, keepBytes }, context) {
		const index = await indexSession(seenLines(await fileOf(id, context), context));
		const messageId = pickBySize(index, keepBytes);
		if (messageId === undefined)
			throw new Refusal("cannot_compact", `Session ${id} holds nothing to compact above what it keeps.`, {
				cut: "nothing_above",
			});
		// The summary is the session's own model's, not the CLI's default.
		const { model } = await claudeSessions.load(id, context);
		return (await compactClaude({ id, messageId, ...(model === undefined ? {} : { model }) }, context)).id;
	},
	async load(id, context) {
		let held = NO_LOAD;
		for await (const line of seenLines(await fileOf(id, context), context)) held = claudeRowLoad(held, line);
		return held;
	},
};

/** Newest first; since the last compaction. */
export async function claudeMessages(id: string, context: SessionContext): Promise<SessionMessage[]> {
	const said = new Map<string, string>();
	const see = (held: unknown) => {
		const row = rowOf(held);
		const uuid = textAt(row, "uuid");
		const text = row && personText(row);
		if (uuid !== undefined && text !== undefined) said.set(uuid, headOf(text, START_CHARS));
	};
	const { tail } = await indexSession(seenLines(await fileOf(id, context), context, see));
	return tail
		.filter((row) => row.delivered && row.openTools === 0)
		.flatMap(({ uuid = "", at }): SessionMessage[] => {
			const text = said.get(uuid);
			return text === undefined ? [] : [{ id: uuid, text, ...(at === undefined ? {} : { time: at }) }];
		})
		.reverse();
}

const cannot = ({ reason, detail }: CutRefused): Refusal => new Refusal("cannot_compact", detail, { cut: reason });

/** The session's own file stays. */
export async function compactClaude(target: CompactTarget, context: SessionContext): Promise<SessionWritten> {
	const { messageId: targetUuid, model } = target;
	const { env, secrets, signal, timeoutMs } = context;
	const source = await fileOf(target.id, context);
	const folder = await folderOf(source);
	if (folder === undefined) throw new Refusal("damaged", `The session ${target.id} names no folder.`);
	const { program, version = "" } = await neededCli(claudeSessions, context);
	const ports: ClonePorts = {
		...fileCutPorts({ source, out: path.dirname(source), cliVersion: version }),
		compact: (sessionId) =>
			runCompact({
				cli: program,
				sessionId,
				cwd: folder,
				env,
				secrets,
				...(model === undefined ? {} : { model }),
				...(timeoutMs === undefined ? {} : { timeoutMs }),
				...(signal ? { signal } : {}),
			}),
	};
	const made = await summarizeAbove(ports, { targetUuid });
	if (!made.ok) throw cannot(made);
	signal?.throwIfAborted();
	const { summaryText } = made;
	const done = await cutSession(ports, { mode: "compact", targetUuid, summaryText, summaryAsIs: true });
	if (!done.ok) throw cannot(done);
	const id = done.sessionId;
	return { ok: true, cli: "claude", id, folder, open: resumed({ id, folder }, program) };
}
