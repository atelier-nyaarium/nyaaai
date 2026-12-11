// Codex's sessions, through its app server.

import { seedTitle } from "@nyaaai/contract/handoff";
import { canonicalJson } from "@nyaaai/contract/json";
import type { Handoff } from "@nyaaai/contract/shapes/handoff";
import type { SessionInfo, SessionRead, StoreLoad } from "@nyaaai/contract/shapes/sessions";
import { trimText, utf8Length } from "@nyaaai/contract/text";
import { systemClock } from "@nyaaai/contract/time";
import { sessionLines } from "../claude/sessionFile";
import {
	type CliSessions,
	notInstalled,
	programOf,
	Refusal,
	readAs,
	type SessionContext,
	unknownSession,
} from "../cliSessions";
import { type Row, rowOf, rowsOf, textAt } from "../handoffReader";
import { summaryAsk } from "../prompts";
import { handoffOfCodex } from "./handoff";
import { type CodexRollout, codexInjected, codexRollout } from "./rollout";
import { CODEX_SEED_VERSIONS, codexCompacted, codexSeed } from "./seed";
import { type CodexSitting, codexSitting } from "./server";

////////////////////////////////
//  Interfaces & Types

/** A rollout file's lines. */
export type RolloutLines = (file: string) => AsyncIterable<string>;

////////////////////////////////
//  Constants

/** A thread was moved on these by hand. */
const CODEX_MOVE_VERSIONS: readonly string[] = ["0.164.0"];

/** A thread was compacted on these by hand. */
const CODEX_COMPACT_VERSIONS: readonly string[] = ["0.164.0"];

const SECOND_MS = 1000;
const PAGE = 200;
const MAX_PAGES = 500;

const USAGE = "thread/tokenUsage/updated";

/** The notice follows the resume's answer. */
const USAGE_WAIT_MS = 2000;

/** Every turn with its items, oldest first. */
const TURNS = { itemsView: "full", sortDirection: "asc" };

const TURN_ENDED = "turn/completed";
const SUMMARY_WAIT_MS = 180_000;

/** A fork that asks for nothing and writes nothing. */
const READS_ONLY = { approvalPolicy: "never", sandbox: "read-only" };

////////////////////////////////
//  Functions & Helpers

const isCount = (value: unknown): value is number => Number.isSafeInteger(value) && (value as number) >= 0;

/** Every row of a list that answers in pages. */
async function pages(sitting: CodexSitting, method: string, params: Row): Promise<Row[]> {
	const all: Row[] = [];
	let cursor: string | null = null;
	for (let page = 0; page < MAX_PAGES; page++) {
		const answer = rowOf(await sitting.call(method, { ...params, limit: PAGE, cursor }));
		if (!Array.isArray(answer?.["data"])) throw new Refusal("damaged", "Codex's list does not read.");
		all.push(...rowsOf(answer["data"]));
		const next: unknown = answer["nextCursor"];
		if (typeof next !== "string") return all;
		cursor = next;
	}
	throw new Refusal("failed", "Codex's list did not end.");
}

/** Its name, else the first line of what it opened with. */
function titleOf(thread: Row): string | undefined {
	const name = trimText(textAt(thread, "name") ?? "");
	const [first = ""] = trimText(textAt(thread, "preview") ?? "").split("\n");
	return name || trimText(first) || undefined;
}

/** Its times are whole seconds. */
function infoOf(thread: Row | undefined): SessionInfo[] {
	const [id, folder] = [textAt(thread, "id"), textAt(thread, "cwd")];
	const updatedAt = thread?.["updatedAt"];
	if (thread === undefined || id === undefined || typeof updatedAt !== "number") return [];
	const title = titleOf(thread);
	return [
		{
			cli: "codex",
			id,
			...(folder === undefined ? {} : { folder }),
			...(title === undefined ? {} : { title }),
			updatedAt: Math.floor(updatedAt * SECOND_MS),
		},
	];
}

/** Without its turns. Nothing when Codex refuses the id. */
async function threadOf(sitting: CodexSitting, id: string): Promise<Row | undefined> {
	const answer = await sitting.call("thread/read", { threadId: id, includeTurns: false }).catch((error: unknown) => {
		if (error instanceof Refusal && error.refused.reason === "cli_refused") return undefined;
		throw error;
	});
	return rowOf(rowOf(answer)?.["thread"]);
}

async function known(sitting: CodexSitting, id: string): Promise<Row> {
	const thread = await threadOf(sitting, id);
	if (thread === undefined) throw unknownSession(codexSessions, id);
	return thread;
}

/** A file that does not read holds none. */
async function rolloutOf(thread: Row, lines: RolloutLines): Promise<CodexRollout> {
	const file = textAt(thread, "path");
	const none: CodexRollout = { messages: [], turns: new Map() };
	return file === undefined ? none : codexRollout(lines(file)).catch(() => none);
}

/** The turn of Codex's own last compaction. */
const ownCompaction = (turns: readonly Row[]): number =>
	turns.findLastIndex((turn) => rowsOf(turn["items"]).some((item) => item["type"] === "contextCompaction"));

/** What stands after its last compaction: the turns, and the bytes of them and of the messages injected since. */
function standing(turns: readonly Row[], rollout: CodexRollout): { turns: Row[]; bytes: number } {
	const at = ownCompaction(turns);
	const from = rollout.turns.get(textAt(turns[at], "id") ?? "") ?? -1;
	const ids = turns.flatMap((turn) => textAt(turn, "id") ?? []);
	const injected = codexInjected(rollout, ids).filter((message) => message.at > from);
	const stands = turns.slice(at + 1);
	const bytes = injected.reduce((sum, { text }) => sum + utf8Length(text), utf8Length(canonicalJson(stands)));
	return { turns: stands, bytes };
}

/** The last request's input and the window, from a usage notice. */
function usageOf(notice: unknown): Pick<StoreLoad, "tokens" | "window"> {
	const usage = rowOf(rowOf(notice)?.["tokenUsage"]);
	const tokens = rowOf(usage?.["last"])?.["inputTokens"];
	const window = usage?.["modelContextWindow"];
	return { ...(isCount(tokens) ? { tokens } : {}), ...(isCount(window) && window > 0 ? { window } : {}) };
}

async function sat<T>(context: SessionContext, work: (sitting: CodexSitting) => Promise<T>): Promise<T> {
	const program = await programOf(codexSessions, context);
	if (program === undefined) throw notInstalled(codexSessions);
	return codexSitting(program, context, work);
}

////////////////////////////////
//  Functions

/** Those not archived. A folder is matched whole. */
export async function codexList(sitting: CodexSitting, { folder }: { folder?: string }): Promise<SessionInfo[]> {
	const below = folder === undefined ? {} : { cwd: folder };
	// Its other list files a moved thread under the folder it began in.
	const threads = await pages(sitting, "thread/list", { useStateDbOnly: true, archived: false, ...below });
	return threads.flatMap(infoOf);
}

export const codexFind = async (sitting: CodexSitting, id: string): Promise<SessionInfo | undefined> =>
	infoOf(await threadOf(sitting, id))[0];

/** Its turns, and the injected messages its app server lists nowhere. */
export async function codexRead(sitting: CodexSitting, id: string, lines: RolloutLines): Promise<SessionRead> {
	const thread = await known(sitting, id);
	const turns = await pages(sitting, "thread/turns/list", { threadId: id, ...TURNS });
	const path = textAt(thread, "path") ?? `codex resume ${id}`;
	const made = handoffOfCodex(thread, turns, await rolloutOf(thread, lines), { path });
	return readAs(made, textAt(thread, "cwd"));
}

/** A thread started in the folder, given the seed and named. One that takes no seed or no name is deleted. */
export async function codexWrite(
	sitting: CodexSitting,
	handoff: Handoff,
	{ folder, model }: { folder: string; model?: string },
): Promise<string> {
	const { name, items } = codexSeed(handoff);
	const chosen = model === undefined ? {} : { model };
	const started = await sitting.call("thread/start", { cwd: folder, ephemeral: false, ...chosen });
	const id = textAt(rowOf(started)?.["thread"], "id");
	if (id === undefined) throw new Refusal("failed", "Codex started no session.");
	try {
		await sitting.call("thread/inject_items", { threadId: id, items });
		await sitting.call("thread/name/set", { threadId: id, name });
	} catch (error) {
		await sitting.call("thread/delete", { threadId: id }).catch(() => {});
		throw error;
	}
	return id;
}

/** A resume under the folder: the id and the history stay. Codex's own list still files it under the old folder. */
export async function codexMove(sitting: CodexSitting, { id, folder }: { id: string; folder: string }): Promise<void> {
	const thread = await known(sitting, id);
	if (textAt(thread, "cwd") === folder) return;
	const params = { threadId: id, cwd: folder, runtimeWorkspaceRoots: [folder], excludeTurns: true };
	const now = textAt(rowOf(rowOf(await sitting.call("thread/resume", params))?.["thread"]), "cwd");
	if (now !== folder) throw new Refusal("failed", `Codex kept session ${id} in ${now ?? "another folder"}.`);
}

/**
 * Its count comes with a resume, which moves the thread's time and appends a settings line.
 * No turn after its last compaction: the bytes alone, and no resume.
 */
export async function codexLoad(sitting: CodexSitting, id: string, lines: RolloutLines): Promise<StoreLoad> {
	const thread = await known(sitting, id);
	const turns = await pages(sitting, "thread/turns/list", { threadId: id, ...TURNS });
	const { turns: stands, bytes } = standing(turns, await rolloutOf(thread, lines));
	if (stands.length === 0) return { bytes };
	const resumed = await sitting.call("thread/resume", { threadId: id, excludeTurns: true });
	const model = textAt(resumed, "model");
	// Another thread's notice is passed over.
	let notice = await sitting.notice(USAGE, USAGE_WAIT_MS);
	while (notice !== undefined && textAt(notice, "threadId") !== id)
		notice = await sitting.notice(USAGE, USAGE_WAIT_MS);
	return { ...usageOf(notice), ...(model === undefined ? {} : { model }), bytes };
}

/**
 * The first turn a compaction keeps: the earliest after Codex's own last compaction whose tail fits `keepBytes`,
 * else the last. Undefined: no turn stands after it, or nothing stands above the first.
 */
export function codexCut(turns: readonly Row[], rollout: CodexRollout, keepBytes: number): number | undefined {
	const own = ownCompaction(turns);
	let cut: number | undefined;
	let tail = 0;
	for (let at = turns.length - 1; at > own; at -= 1) {
		tail += utf8Length(canonicalJson(turns[at]));
		if (cut !== undefined && tail > keepBytes) break;
		cut = at;
	}
	if (cut !== 0) return cut;
	const ids = turns.flatMap((turn) => textAt(turn, "id") ?? []);
	const starts = rollout.turns.get(ids[0] ?? "") ?? Number.POSITIVE_INFINITY;
	return codexInjected(rollout, ids).some((message) => message.at < starts) ? 0 : undefined;
}

/** The answer of one turn on a thread. Nothing when it does not end in `waitMs`, or ends another way. */
async function answered(sitting: CodexSitting, thread: string, text: string, waitMs: number): Promise<string> {
	const started = await sitting.call("turn/start", { threadId: thread, input: [{ type: "text", text }] });
	const id = textAt(rowOf(started)?.["turn"], "id");
	const until = systemClock.nowMs() + waitMs;
	const ended = async () =>
		rowOf(rowOf(await sitting.notice(TURN_ENDED, Math.max(0, until - systemClock.nowMs())))?.["turn"]);
	// Another turn's notice is passed over.
	let turn = await ended();
	while (turn !== undefined && textAt(turn, "id") !== id) turn = await ended();
	if (turn?.["status"] !== "completed") return "";
	const said = rowsOf(turn["items"]).filter((item) => item["type"] === "agentMessage");
	return trimText(said.map((item) => textAt(item, "text") ?? "").join("\n\n"));
}

/**
 * A new thread that holds a summary and the turns that fit `keepBytes`, as messages. Answers its id; the old one stays.
 * The summary is one turn on a fork of what stands above, which Codex does not keep.
 * A new thread, since a revert keeps the messages injected before a thread's first turn.
 */
export async function codexCompact(
	sitting: CodexSitting,
	{ id, keepBytes, waitMs = SUMMARY_WAIT_MS }: { id: string; keepBytes: number; waitMs?: number },
	lines: RolloutLines,
): Promise<string> {
	const thread = await known(sitting, id);
	const turns = await pages(sitting, "thread/turns/list", { threadId: id, ...TURNS });
	const rollout = await rolloutOf(thread, lines);
	const cut = codexCut(turns, rollout, keepBytes);
	const first = textAt(turns[cut ?? -1], "id");
	if (first === undefined)
		throw new Refusal("cannot_compact", `Session ${id} holds nothing to compact above what it keeps.`, {
			cut: "nothing_above",
		});
	const fork = { threadId: id, beforeTurnId: first, ephemeral: true, excludeTurns: true, ...READS_ONLY };
	const forked = rowOf(await sitting.call("thread/fork", fork));
	const above = textAt(forked?.["thread"], "id");
	const summary = above === undefined ? "" : await answered(sitting, above, summaryAsk, waitMs);
	if (summary === "") throw new Refusal("cannot_compact", "Codex made no summary.", { cut: "compact_failed" });
	const since = {
		messages: rollout.messages.filter(({ at }) => at > (rollout.turns.get(first) ?? -1)),
		turns: rollout.turns,
	};
	const path = textAt(thread, "path") ?? `codex resume ${id}`;
	const { handoff } = readAs(handoffOfCodex(thread, turns.slice(cut), since, { path }), undefined);
	const model = textAt(forked, "model");
	const made = { cwd: textAt(thread, "cwd"), ephemeral: false, ...(model === undefined ? {} : { model }) };
	const now = textAt(rowOf(await sitting.call("thread/start", made))?.["thread"], "id");
	if (now === undefined) throw new Refusal("failed", "Codex started no session.");
	try {
		await sitting.call("thread/inject_items", { threadId: now, items: codexCompacted(handoff, summary) });
		await sitting.call("thread/name/set", { threadId: now, name: titleOf(thread) ?? seedTitle(handoff) });
	} catch (error) {
		await sitting.call("thread/delete", { threadId: now }).catch(() => {});
		throw error;
	}
	return now;
}

export const codexSessions: CliSessions = {
	cli: "codex",
	name: "Codex",
	command: "codex",
	provenVersions: CODEX_SEED_VERSIONS,
	async list(where, context) {
		const program = await programOf(codexSessions, context);
		if (program === undefined) return [];
		return codexSitting(program, context, (sitting) => codexList(sitting, where));
	},
	async find(id, context) {
		const program = await programOf(codexSessions, context);
		if (program === undefined || id === "") return undefined;
		return codexSitting(program, context, (sitting) => codexFind(sitting, id));
	},
	async read(source, context) {
		if ("file" in source) throw new Refusal("not_supported", "Codex reads a session by its id.");
		return sat(context, (sitting) => codexRead(sitting, source.id, sessionLines));
	},
	write: (handoff, { program, folder, model }, context) =>
		codexSitting(program, context, (sitting) =>
			codexWrite(sitting, handoff, { folder, ...(model === undefined ? {} : { model }) }),
		),
	open: ({ id, folder, model }, program) => ({
		program,
		args: ["resume", "--cd", folder, ...(model === undefined ? [] : ["--model", model]), id],
		cwd: folder,
	}),
	movedVersions: CODEX_MOVE_VERSIONS,
	move: ({ id, folder, program }, context) =>
		codexSitting(program, context, (sitting) => codexMove(sitting, { id, folder })),
	compactedVersions: CODEX_COMPACT_VERSIONS,
	compact: ({ id, program, keepBytes }, context) =>
		codexSitting(program, context, (sitting) => codexCompact(sitting, { id, keepBytes }, sessionLines)),
	load: (id, context) => sat(context, (sitting) => codexLoad(sitting, id, sessionLines)),
};
