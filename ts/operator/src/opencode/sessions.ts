// OpenCode's sessions, through its CLI.

import { readFile } from "node:fs/promises";
import { setTimeout as sleep } from "node:timers/promises";
import { parseJson } from "@nyaaai/contract/json";
import type { SessionInfo } from "@nyaaai/contract/shapes/sessions";
import { encodePathSegment } from "@nyaaai/contract/text";
import {
	type CliSessions,
	keptText,
	namedFile,
	noSummary,
	notInstalled,
	PORTS,
	printedBy,
	programOf,
	Refusal,
	readAs,
	type SessionContext,
	tooShort,
	unknownSession,
} from "../cliSessions";
import { rowOf, rowsOf, textAt } from "../handoffReader";
import { openCodeLoad } from "../sessionLoad";
import { type OpenCodeCut, openCodeClone, openCodeCompacted, openCodeCut, openCodeSummary } from "./compact";
import { handoffOfOpenCode } from "./handoff";
import { OPENCODE_SEED_VERSIONS, type OpenCodeModel, openCodeSeed } from "./seed";

////////////////////////////////
//  Interfaces & Types

/** A session's export, and the folder it goes under. */
interface Held {
	text: string;
	folder: string | undefined;
}

////////////////////////////////
//  Constants

/** A whole session was moved on these by hand. */
const OPENCODE_MOVE_VERSIONS: readonly string[] = ["2.4.3"];

/** A session was compacted on these by hand. */
const OPENCODE_COMPACT_VERSIONS: readonly string[] = ["2.4.3"];

/** Its own default is 50. */
const ALL = "limit=100000&order=desc&parentID=null&archived=false";

/** Between looks at a clone for its compaction. */
const COMPACT_POLL_MS = 1000;

/** A clone's compaction, when the context names no time. */
const COMPACT_WAIT_MS = 180_000;

/** Parents followed up from a running session before giving up. */
const ANCESTRY_DEPTH = 64;

////////////////////////////////
//  Functions & Helpers

function modelOf(text: string): OpenCodeModel {
	const at = text.indexOf("/");
	if (at < 1 || at === text.length - 1) throw new Refusal("bad_model", "OpenCode takes a model as provider/model.");
	return { providerID: text.slice(0, at), id: text.slice(at + 1) };
}

const folderOf = (info: unknown): string | undefined => textAt(rowOf(info)?.["location"], "directory");

function infoOf(row: unknown): SessionInfo[] {
	const [id, folder, title] = [textAt(row, "id"), folderOf(row), textAt(row, "title")];
	const updatedAt = rowOf(rowOf(row)?.["time"])?.["updated"];
	if (id === undefined || typeof updatedAt !== "number") return [];
	return [
		{
			cli: "opencode",
			id,
			...(folder === undefined ? {} : { folder }),
			...(title === undefined ? {} : { title }),
			updatedAt: Math.floor(updatedAt),
		},
	];
}

async function asked(program: string, request: string, context: SessionContext): Promise<unknown> {
	const printed = await printedBy(openCodeSessions, context, { program, args: () => ["api", "get", request] });
	return rowOf(parseJson(printed))?.["data"];
}

async function exported(id: string, context: SessionContext): Promise<string> {
	const program = await programOf(openCodeSessions, context);
	if (program === undefined) throw notInstalled(openCodeSessions);
	// An id is no option.
	if (id.startsWith("-")) throw unknownSession(openCodeSessions, id);
	try {
		return await printedBy(openCodeSessions, context, { program, args: () => ["session", "export", id] });
	} catch (error) {
		if (error instanceof Refusal && !(await openCodeSessions.find(id, context)))
			throw new Refusal("not_found", error.refused.detail);
		throw error;
	}
}

/** An export that names its session. */
async function whole(id: string, context: SessionContext): Promise<string> {
	const text = await exported(id, context);
	if (textAt(rowOf(parseJson(text))?.["info"], "id") !== id)
		throw new Refusal("damaged", `OpenCode's export of session ${id} does not read.`);
	return text;
}

/**
 * Refuses a session with a subagent still running. The delete before an import takes every subagent session with it.
 */
async function noSubagentRunning(
	id: string,
	program: string,
	act: "moved" | "compacted",
	context: SessionContext,
): Promise<void> {
	const running = Object.keys(rowOf(await asked(program, "/api/session/active", context)) ?? {});
	for (const other of running) {
		let at: string | undefined = other;
		for (let step = 0; at !== undefined && at !== id && step < ANCESTRY_DEPTH; step += 1)
			at = textAt(await asked(program, `/api/session/${encodePathSegment(at)}`, context), "parentID");
		if (other !== id && at === id)
			throw new Refusal(
				"not_supported",
				`OpenCode session ${id} has a subagent still running and cannot be ${act}.`,
			);
	}
}

/**
 * Deletes a session and imports `made` under its id. Past the delete it runs whole, stopped or not.
 * Answers whether `made` landed. One that did not goes back as `was`; one that cannot leaves `was` in a file the refusal names.
 */
async function replaced(
	{ id, program }: { id: string; program: string },
	made: Held,
	was: Held,
	context: SessionContext,
): Promise<boolean> {
	const { signal: _stopped, ...whole } = context;
	const into = ({ text, folder }: Held) => {
		const under = folder === undefined ? [] : ["--directory", folder];
		const args = (file: string) => ["session", "import", ...under, file];
		// An import that changed nothing also exits 0.
		return printedBy(openCodeSessions, whole, { program, args, cwd: folder ?? context.home, text }).then(
			() => openCodeSessions.find(id, whole),
			() => undefined,
		);
	};
	context.signal?.throwIfAborted();
	await printedBy(openCodeSessions, whole, { program, args: () => ["session", "delete", id] });
	const landed = await into(made);
	if (landed !== undefined && (made.folder === undefined || landed.folder === made.folder)) return true;
	if (landed !== undefined)
		throw new Refusal("failed", `OpenCode kept session ${id} in ${landed.folder ?? "another folder"}.`);
	if ((await into(was)) !== undefined) return false;
	const kept = await keptText(`${id}.json`, was.text, context);
	throw new Refusal("failed", `OpenCode did not take session ${id} back. Its export is kept in ${kept}.`);
}

/** OpenCode's own summary of what stands above a cut. It compacts a clone, which is then deleted. */
async function summarized(
	program: string,
	text: string,
	cut: OpenCodeCut,
	folder: string | undefined,
	context: SessionContext,
): Promise<string> {
	const clone = openCodeClone(text, cut, PORTS.ids);
	const id = textAt(rowOf(parseJson(clone))?.["info"], "id") ?? "";
	const under = folder === undefined ? [] : ["--directory", folder];
	const args = (file: string) => ["session", "import", ...under, file];
	await printedBy(openCodeSessions, context, { program, args, cwd: folder ?? context.home, text: clone });
	try {
		const request = `/api/session/${encodePathSegment(id)}/compact`;
		await printedBy(openCodeSessions, context, { program, args: () => ["api", "post", request, "-d", "{}"] });
		// The request answers at once; the compaction lands later.
		const until = PORTS.clock.nowMs() + (context.timeoutMs ?? COMPACT_WAIT_MS);
		for (;;) {
			const made = openCodeSummary(await exported(id, context), cut.above.length);
			if (made !== undefined && made !== "failed") return made.summary;
			if (made === "failed" || PORTS.clock.nowMs() >= until) throw noSummary(openCodeSessions);
			await sleep(COMPACT_POLL_MS, undefined, { signal: context.signal });
		}
	} finally {
		const { signal: _stopped, ...whole } = context;
		await printedBy(openCodeSessions, whole, { program, args: () => ["session", "delete", id] }).catch(() => {});
	}
}

export const openCodeSessions: CliSessions = {
	cli: "opencode",
	name: "OpenCode",
	command: "opencode",
	ownFolder: ".opencode/bin",
	provenVersions: OPENCODE_SEED_VERSIONS,
	async list({ folder }, context) {
		const program = await programOf(openCodeSessions, context);
		if (program === undefined) return [];
		const below = folder === undefined ? "" : `&directory=${encodePathSegment(folder)}`;
		return rowsOf(await asked(program, `/api/session?${ALL}${below}`, context)).flatMap(infoOf);
	},
	async find(id, context) {
		const program = await programOf(openCodeSessions, context);
		if (program === undefined || id === "") return undefined;
		const found = await asked(program, `/api/session/${encodePathSegment(id)}`, context).catch((error) => {
			if (error instanceof Refusal) return undefined;
			throw error;
		});
		return infoOf(found)[0];
	},
	async read(source, context) {
		const named = "file" in source;
		const text = named ? await readFile(await namedFile(source.file), "utf8") : await exported(source.id, context);
		const place = named ? source.file : `opencode session export ${source.id}`;
		const made = handoffOfOpenCode(text, { path: place });
		return readAs(made, folderOf(rowOf(parseJson(text))?.["info"]));
	},
	async write(handoff, { program, folder, model }, context) {
		const chosen = model === undefined ? {} : { model: modelOf(model) };
		const text = openCodeSeed(handoff, { ...PORTS, folder, ...chosen });
		const args = (held: string) => ["session", "import", "--directory", folder, held];
		await printedBy(openCodeSessions, context, { program, args, cwd: folder, text });
		return textAt(rowOf(parseJson(text))?.["info"], "id") ?? "";
	},
	open: ({ id, folder }, program) => ({ program, args: ["--session", id, folder], cwd: folder }),
	movedVersions: OPENCODE_MOVE_VERSIONS,
	/** Out as an export, deleted, and in again under the folder. A reply's response id and finish reason are lost. */
	async move({ id, folder, program }, context) {
		const held = await openCodeSessions.find(id, context);
		if (held === undefined) throw unknownSession(openCodeSessions, id);
		if (held.folder === folder) return;
		await noSubagentRunning(id, program, "moved", context);
		const text = await whole(id, context);
		const landed = await replaced({ id, program }, { text, folder }, { text, folder: held.folder }, context);
		if (!landed) throw new Refusal("failed", `OpenCode did not take session ${id} in ${folder}.`);
	},
	/** OpenCode's own summary of what stands above the cut, made on a clone, goes in as its compaction message. */
	compactedVersions: OPENCODE_COMPACT_VERSIONS,
	async compact({ id, program, keepBytes }, context) {
		const held = await openCodeSessions.find(id, context);
		if (held === undefined) throw unknownSession(openCodeSessions, id);
		await noSubagentRunning(id, program, "compacted", context);
		const text = await whole(id, context);
		const cut = openCodeCut(text, keepBytes);
		if (cut === undefined) throw tooShort(id);
		const summary = await summarized(program, text, cut, held.folder, context);
		const was = { text, folder: held.folder };
		const made = { text: openCodeCompacted(text, cut, summary, PORTS), folder: held.folder };
		if (!(await replaced({ id, program }, made, was, context)))
			throw new Refusal("failed", `OpenCode failed to save the compacted session. Session ${id} is unchanged.`);
		return id;
	},
	async load(id, context) {
		const text = await exported(id, context);
		const program = await programOf(openCodeSessions, context);
		// A window is its service's to give; the count stands without one.
		const models =
			program === undefined ? undefined : await asked(program, "/api/model", context).catch(() => undefined);
		context.signal?.throwIfAborted();
		return openCodeLoad(text, models);
	},
};
