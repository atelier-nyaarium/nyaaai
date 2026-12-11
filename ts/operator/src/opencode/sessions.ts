// OpenCode's sessions, through its CLI.

import { readFile } from "node:fs/promises";
import { parseJson } from "@nyaaai/contract/json";
import type { SessionInfo } from "@nyaaai/contract/shapes/sessions";
import { encodePathSegment } from "@nyaaai/contract/text";
import {
	type CliSessions,
	keptText,
	namedFile,
	notInstalled,
	PORTS,
	printedBy,
	programOf,
	Refusal,
	readAs,
	type SessionContext,
	unknownSession,
} from "../cliSessions";
import { rowOf, rowsOf, textAt } from "../handoffReader";
import { openCodeLoad } from "../sessionLoad";
import { handoffOfOpenCode } from "./handoff";
import { OPENCODE_SEED_VERSIONS, type OpenCodeModel, openCodeSeed } from "./seed";

////////////////////////////////
//  Constants

/** A whole session was moved on these by hand. */
const OPENCODE_MOVE_VERSIONS: readonly string[] = ["2.4.3"];

/** Its own default is 50. */
const ALL = "limit=100000&order=desc&parentID=null&archived=false";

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
		const started = await asked(program, `/api/session?limit=1&parentID=${encodePathSegment(id)}`, context);
		if (rowsOf(started).length > 0)
			throw new Refusal("not_supported", "An OpenCode session that started others does not move with them.");
		const text = await exported(id, context);
		if (textAt(rowOf(parseJson(text))?.["info"], "id") !== id)
			throw new Refusal("damaged", `OpenCode's export of session ${id} does not read.`);
		// Past the delete it ends in a folder or in a kept file, stopped or not.
		const { signal: _stopped, ...whole } = context;
		const into = (to: string | undefined) => {
			const under = to === undefined ? [] : ["--directory", to];
			const args = (file: string) => ["session", "import", ...under, file];
			return printedBy(openCodeSessions, whole, { program, args, cwd: to ?? folder, text });
		};
		context.signal?.throwIfAborted();
		await printedBy(openCodeSessions, whole, { program, args: () => ["session", "delete", id] });
		// An import that changed nothing also exits 0.
		const landed = await into(folder).then(
			() => openCodeSessions.find(id, whole),
			() => undefined,
		);
		if (landed?.folder === folder) return;
		if (landed !== undefined)
			throw new Refusal("failed", `OpenCode kept session ${id} in ${landed.folder ?? "another folder"}.`);
		const back = await into(held.folder).then(
			() => openCodeSessions.find(id, whole),
			() => undefined,
		);
		if (back !== undefined) throw new Refusal("failed", `OpenCode did not take session ${id} in ${folder}.`);
		const kept = await keptText(`${id}.json`, text, context);
		throw new Refusal("failed", `OpenCode did not take session ${id} back. Its export is kept in ${kept}.`);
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
