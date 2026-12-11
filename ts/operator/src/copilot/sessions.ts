// GitHub Copilot CLI's session store.

import { copyFile, readFile, rm } from "node:fs/promises";
import path from "node:path";
import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import type { SessionInfo } from "@nyaaai/contract/shapes/sessions";
import { hasControl, trimText } from "@nyaaai/contract/text";
import { isFileName } from "../claude/sessionRow";
import { replaceFile } from "../cliRun";
import {
	type CliSessions,
	fileTime,
	namedFile,
	namesIn,
	PORTS,
	printedBy,
	Refusal,
	readAs,
	resumed,
	type SessionContext,
	seenLines,
	unknownSession,
} from "../cliSessions";
import { rowOf, textAt } from "../handoffReader";
import { summaryAsk, summaryStands } from "../prompts";
import { copilotRowLoad, NO_LOAD } from "../sessionLoad";
import { copilotCompacted, copilotCut } from "./compact";
import { handoffOfCopilot } from "./handoff";
import { COPILOT_SEED_VERSIONS, copilotSeed } from "./seed";

////////////////////////////////
//  Constants

/** A whole session was moved on these by hand. */
const COPILOT_MOVE_VERSIONS: readonly string[] = ["1.0.117", "1.0.124"];

/** A session was compacted on these by hand. */
const COPILOT_COMPACT_VERSIONS: readonly string[] = ["1.0.124"];

const WORKSPACE = "workspace.yaml";
/** A session's events as its last compaction found them, beside them. */
const BEFORE = "events.before-compaction.jsonl";
/** What plain YAML text does not start with. */
const YAML_OPENERS = "!&*-?|>'\"%@`{}[],#:";

////////////////////////////////
//  Functions & Helpers

const storeOf = ({ env, home }: SessionContext): string =>
	path.join(env["COPILOT_HOME"] ?? path.join(home, ".copilot"), "session-state");

const eventsOf = (id: string, context: SessionContext): string => path.join(storeOf(context), id, "events.jsonl");

async function fileOf(id: string, context: SessionContext): Promise<string> {
	const file = eventsOf(id, context);
	if (!isFileName(id) || (await fileTime(file)) === undefined) throw unknownSession(copilotSessions, id);
	return file;
}

/** A top-level text of a YAML map; a block text reads as absent. */
function yamlText(text: string, key: string): string | undefined {
	const lines = text.split("\n");
	const at = lines.findIndex((line) => line.startsWith(`${key}:`));
	if (at < 0) return undefined;
	const below = lines.slice(at + 1);
	const end = below.findIndex((line) => !line.startsWith(" "));
	const folded = [(lines[at] ?? "").slice(key.length + 1), ...below.slice(0, end < 0 ? below.length : end)];
	const value = trimText(folded.map(trimText).join(" "));
	if (value === "" || value.startsWith("|") || value.startsWith(">")) return undefined;
	if (value.startsWith("'")) return value.slice(1, -1).replaceAll("''", "'");
	if (!value.startsWith('"')) return value;
	const quoted = parseJson(value);
	return typeof quoted === "string" ? quoted : undefined;
}

/** Text a YAML map takes as it stands. */
function isPlainYaml(text: string): boolean {
	if (text === "" || text !== trimText(text) || hasControl(text)) return false;
	if (YAML_OPENERS.includes(text[0] ?? "") || text.endsWith(":")) return false;
	return !text.includes(": ") && !text.includes(" #");
}

/** A YAML map with one top-level text set; added at the end when absent. */
export function yamlWith(text: string, key: string, value: string): string {
	const lines = text.split("\n");
	const line = `${key}: ${isPlainYaml(value) ? value : stringifyJson(value)}`;
	const at = lines.findIndex((held) => held.startsWith(`${key}:`));
	if (at < 0) return `${text}${text === "" || text.endsWith("\n") ? "" : "\n"}${line}\n`;
	const below = lines.slice(at + 1).findIndex((held) => !held.startsWith(" "));
	const end = below < 0 ? lines.length : at + 1 + below;
	return [...lines.slice(0, at), line, ...lines.slice(end)].join("\n");
}

const workspaceOf = (id: string, context: SessionContext): string => path.join(storeOf(context), id, WORKSPACE);

async function infoOf(id: string, context: SessionContext): Promise<SessionInfo | undefined> {
	const updatedAt = isFileName(id) ? await fileTime(eventsOf(id, context)) : undefined;
	if (updatedAt === undefined) return undefined;
	const workspace = await readFile(workspaceOf(id, context), "utf8").catch(() => "");
	const [folder, title] = [yamlText(workspace, "cwd"), yamlText(workspace, "name")];
	return {
		cli: "copilot",
		id,
		...(folder === undefined ? {} : { folder }),
		...(title === undefined ? {} : { title }),
		updatedAt,
	};
}

/** The summary a clone of the events gives when asked. The clone's folder is then removed. */
async function summarized(
	lines: readonly string[],
	{ program, file, folder, model }: { program: string; file: string; folder: string; model?: string },
	context: SessionContext,
): Promise<string> {
	async function* held(): AsyncGenerator<string> {
		yield* lines;
	}
	const { handoff } = readAs(await handoffOfCopilot(held(), { path: file }), undefined);
	const clone = await copilotSessions.write(handoff, { program, folder }, context);
	try {
		const chosen = model === undefined ? [] : ["--model", model];
		const args = () => [...chosen, `--session-id=${clone}`, "-s", "-p", summaryAsk];
		const summary = trimText(await printedBy(copilotSessions, context, { program, args, cwd: folder }));
		if (summary === "")
			throw new Refusal("cannot_compact", "GitHub Copilot CLI made no summary.", { cut: "compact_failed" });
		return summary;
	} finally {
		if (isFileName(clone))
			await rm(path.join(storeOf(context), clone), { recursive: true, force: true }).catch(() => {});
	}
}

export const copilotSessions: CliSessions = {
	cli: "copilot",
	name: "GitHub Copilot CLI",
	command: "copilot",
	provenVersions: COPILOT_SEED_VERSIONS,
	async list({ folder }, context) {
		const infos: SessionInfo[] = [];
		for (const id of await namesIn(storeOf(context))) {
			context.signal?.throwIfAborted();
			const info = await infoOf(id, context);
			if (info && (folder === undefined || info.folder === folder)) infos.push(info);
		}
		return infos;
	},
	find: infoOf,
	async read(source, context) {
		const file = "file" in source ? await namedFile(source.file) : await fileOf(source.id, context);
		let newest: string | undefined;
		const lines = seenLines(file, context, (row) => {
			newest = textAt(rowOf(rowOf(rowOf(row)?.["data"])?.["context"]), "cwd") ?? newest;
		});
		const made = await handoffOfCopilot(lines, { path: file });
		// A moved session's events name its old folder until it is resumed.
		const held = "file" in source ? undefined : (await infoOf(source.id, context))?.folder;
		return readAs(made, held ?? newest);
	},
	async write(handoff, { program, folder }, context) {
		const text = copilotSeed(handoff, PORTS);
		const options = ["--output", "json", "--working-directory", folder];
		const args = (held: string) => ["sessions", "import", ...options, held];
		const printed = await printedBy(copilotSessions, context, { program, args, cwd: folder, text });
		const id = textAt(parseJson(printed), "sessionId");
		if (id === undefined) throw new Refusal("cli_refused", "GitHub Copilot CLI named no session.");
		return id;
	},
	open: resumed,
	movedVersions: COPILOT_MOVE_VERSIONS,
	// The CLI writes the folder into its events and its index when the session is next resumed.
	async move({ id, folder }, context) {
		await fileOf(id, context);
		const file = workspaceOf(id, context);
		const text = await readFile(file, "utf8").catch(() => "");
		await replaceFile(file, yamlWith(text, "cwd", folder), context.signal);
	},
	compactedVersions: COPILOT_COMPACT_VERSIONS,
	// The session's last model summarizes it. The events before stay beside the events.
	async compact({ id, program, keepBytes }, context) {
		const file = await fileOf(id, context);
		const lines: string[] = [];
		for await (const line of seenLines(file, context)) lines.push(line);
		const cut = copilotCut(lines, keepBytes);
		if (cut === undefined)
			throw new Refusal("cannot_compact", `Session ${id} holds nothing to compact above what it keeps.`, {
				cut: "nothing_above",
			});
		const folder = (await infoOf(id, context))?.folder ?? context.home;
		const { model } = lines.reduce(copilotRowLoad, NO_LOAD);
		const above = lines.slice(0, cut.keep);
		const summary = await summarized(
			above,
			{ program, file, folder, ...(model === undefined ? {} : { model }) },
			context,
		);
		const made = copilotCompacted(lines, cut, summaryStands({ summary }), PORTS);
		await copyFile(file, path.join(path.dirname(file), BEFORE));
		await replaceFile(file, made.map((line) => `${line}\n`).join(""), context.signal);
		return id;
	},
	async load(id, context) {
		let held = NO_LOAD;
		for await (const line of seenLines(await fileOf(id, context), context)) held = copilotRowLoad(held, line);
		return held;
	},
};
