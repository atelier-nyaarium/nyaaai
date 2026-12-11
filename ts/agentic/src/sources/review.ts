// What held content would do, read for the person who approves it.

import { parseJson } from "@nyaaai/contract/json";
import { sortedTexts } from "@nyaaai/contract/order";
import type { Place, Review, ReviewRefusal, SkillReview, SourceKind, StoreCaps } from "@nyaaai/contract/shapes/sources";
import { strictUtf8, trimText } from "@nyaaai/contract/text";
import type { Folder } from "@nyaaai/process/folder";
import { fieldOf, fieldsOf } from "../kinds/readers";
import {
	MARKETPLACE_FILE,
	moded,
	PLUGIN_FILE,
	readMarketplace,
	readPlugin,
	readSkill,
	SKILL_FILE,
	skillFolders,
} from "./parse";
import { heldNow, STORE_CAPS } from "./store";

////////////////////////////////
//  Interfaces & Types

export type Reviewed = { ok: true; review: Review } | { ok: false; why: ReviewRefusal };

////////////////////////////////
//  Constants

/** A plugin's parts nothing loads, by its manifest's key and the file or folder each sits in by default. */
const NOT_LOADED: ReadonlyArray<readonly [part: string, at?: string]> = [
	["agents", "agents/"],
	["commands", "commands/"],
	["hooks", "hooks/"],
	["lspServers", ".lsp.json"],
	["mcpServers", ".mcp.json"],
	["monitors", "monitors/"],
	["outputStyles", "output-styles/"],
	// Skills outside `skills/`, which the manifest alone names.
	["skills"],
	["themes", "themes/"],
	["workflows"],
];

/** Manifest keys under `experimental`. */
const EXPERIMENTAL = ["monitors", "themes"];

/** Opens a command a skill's text asks to be run. */
const COMMAND_OPEN = "!`";

const FENCE = "```";

/** Opens a fence whose lines are run. */
const COMMAND_FENCE = "```!";

////////////////////////////////
//  Functions & Helpers

/** Each `` !`command` `` of a line. The `!` starts the line or follows a space. */
function inlineCommands(line: string, commands: string[]): void {
	let from = 0;
	for (;;) {
		const open = line.indexOf(COMMAND_OPEN, from);
		if (open < 0) return;
		const start = open + COMMAND_OPEN.length;
		const close = line.indexOf("`", start);
		if (close < 0) return;
		const led = open === 0 || line[open - 1] === " " || line[open - 1] === "\t";
		if (led && trimText(line.slice(start, close)) !== "") commands.push(line.slice(start, close));
		from = led ? close + 1 : start;
	}
}

/** Each command of a skill's text, in order: inline, and a line of a fence opened with `!`. */
export function skillCommands(text: string): string[] {
	const commands: string[] = [];
	let fenced = false;
	for (const raw of text.split("\n")) {
		const line = trimText(raw);
		if (fenced) {
			if (line.startsWith(FENCE)) fenced = false;
			else if (line !== "") commands.push(line);
		} else if (line.startsWith(COMMAND_FENCE)) fenced = true;
		else inlineCommands(raw, commands);
	}
	return commands;
}

function skillOf(folder: string, name: string, files: readonly string[], text: string | undefined): SkillReview {
	const read = text === undefined ? undefined : readSkill(text);
	const under = folder === "" ? "" : `skills/${folder}/`;
	const own = files.filter((file) => file.startsWith(under)).map((file) => file.slice(under.length));
	if (read === undefined) return { folder, name, files: own, commands: [], unreadable: true };
	return {
		folder,
		name: read.header.name ?? name,
		...(read.header.description === undefined ? {} : { description: read.header.description }),
		...moded(read.header),
		files: own,
		commands: skillCommands(read.body),
	};
}

/** A plugin's parts nothing loads: those its files hold, and those its manifest names. */
function notLoaded(files: readonly string[], manifest: string | undefined): string[] {
	const named = (manifest === undefined ? undefined : fieldsOf(parseJson(manifest))) ?? {};
	const trial = fieldsOf(fieldOf(named, "experimental")) ?? {};
	const parts = NOT_LOADED.filter(([part, at]) => {
		if (fieldOf(named, part) !== undefined) return true;
		if (EXPERIMENTAL.includes(part) && fieldOf(trial, part) !== undefined) return true;
		if (at === undefined) return false;
		return files.some((file) => (at.endsWith("/") ? file.startsWith(at) : file === at));
	});
	return sortedTexts(parts.map(([part]) => part));
}

/**
 * Reads held content. `at` places a marketplace's listed plugins.
 * `name` names a skill whose header has none.
 */
export async function review(
	store: Folder,
	hash: string,
	what: SourceKind,
	at: Place,
	name: string,
	caps: StoreCaps = STORE_CAPS,
): Promise<Reviewed> {
	const held = await heldNow(store, hash, caps);
	if (held === undefined) return { ok: false, why: "missing" };
	if (held.hash !== hash) return { ok: false, why: "changed" };
	const text = async (file: string): Promise<string | undefined> => {
		const read = held.files.includes(file) ? await store.read(`${hash}/${file}`, caps.fileBytes) : undefined;
		return read?.ok === true ? strictUtf8(read.bytes) : undefined;
	};
	const base = { what, hash, skills: [], notLoaded: [] };
	if (what === "marketplace") {
		const listing = await text(MARKETPLACE_FILE);
		const marketplace = listing === undefined ? undefined : readMarketplace(listing, at);
		return marketplace === undefined
			? { ok: false, why: "unreadable" }
			: { ok: true, review: { ...base, marketplace } };
	}
	if (what === "skill") {
		return { ok: true, review: { ...base, skills: [skillOf("", name, held.files, await text(SKILL_FILE))] } };
	}
	const manifest = await text(PLUGIN_FILE);
	const plugin = manifest === undefined ? undefined : readPlugin(manifest);
	if (manifest !== undefined && plugin === undefined) return { ok: false, why: "unreadable" };
	const skills: SkillReview[] = [];
	for (const folder of skillFolders(held.files)) {
		skills.push(skillOf(folder, folder, held.files, await text(`skills/${folder}/${SKILL_FILE}`)));
	}
	return {
		ok: true,
		review: {
			...base,
			...(plugin === undefined ? {} : { plugin }),
			skills,
			notLoaded: notLoaded(held.files, manifest),
		},
	};
}
