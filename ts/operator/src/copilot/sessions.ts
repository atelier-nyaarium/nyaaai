// GitHub Copilot CLI's session store.

import { readFile } from "node:fs/promises";
import path from "node:path";
import { parseJson } from "@nyaaai/contract/json";
import type { SessionInfo } from "@nyaaai/contract/shapes/sessions";
import { trimText } from "@nyaaai/contract/text";
import { isFileName } from "../claude/sessionRow";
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
import { handoffOfCopilot } from "./handoff";
import { COPILOT_SEED_VERSIONS, copilotSeed } from "./seed";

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

async function infoOf(id: string, context: SessionContext): Promise<SessionInfo | undefined> {
	const updatedAt = isFileName(id) ? await fileTime(eventsOf(id, context)) : undefined;
	if (updatedAt === undefined) return undefined;
	const workspace = await readFile(path.join(storeOf(context), id, "workspace.yaml"), "utf8").catch(() => "");
	const [folder, title] = [yamlText(workspace, "cwd"), yamlText(workspace, "name")];
	return {
		cli: "copilot",
		id,
		...(folder === undefined ? {} : { folder }),
		...(title === undefined ? {} : { title }),
		updatedAt,
	};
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
		const made = await handoffOfCopilot(lines, { path: file, secrets: context.secrets });
		return readAs(made, newest);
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
};
