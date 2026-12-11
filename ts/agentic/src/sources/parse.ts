// A pasted string to a place, and the files that say what a source holds.

import { parseJson } from "@nyaaai/contract/json";
import { sortedTexts } from "@nyaaai/contract/order";
import { collapsedLine, isModeName } from "@nyaaai/contract/reminder";
import type {
	MarketPlugin,
	Marketplace,
	Pasted,
	Place,
	PlaceRefusal,
	PluginManifest,
	SkillHeader,
	SourceKind,
} from "@nyaaai/contract/shapes/sources";
import { asciiLower } from "@nyaaai/contract/text";
import { type Fields, fieldOf, fieldsOf, textField } from "../kinds/readers";
import { frontMatter } from "./frontMatter";

////////////////////////////////
//  Interfaces & Types

type GitHubPlace = Extract<Place, { kind: "github" }>;

/** A place, or why there is none. */
export type Placed = Place | PlaceRefusal;

////////////////////////////////
//  Constants & Init

/** The front matter key that names a skill's agent modes: `a, b` or a list. */
const MODE_KEY = "agent-mode";

/** The front matter key that holds a skill's notice lines: a block or a list. */
const NOTICE_KEY = "sticky-notice";

export const MARKETPLACE_FILE = ".claude-plugin/marketplace.json";

export const PLUGIN_FILE = ".claude-plugin/plugin.json";

export const SKILL_FILE = "SKILL.md";

export const SKILLS_FOLDER = "skills";

const GITHUB = "github.com";

const GITHUB_RAW = "raw.githubusercontent.com";

const SHA_LENGTH = 40;

/** The first a source's files make it is what it is. */
const SOURCE_KINDS: readonly SourceKind[] = ["marketplace", "plugin", "skill"];

/** URL schemes a repository is cloned over. */
const CLONED_OVER = ["https", "http", "ssh", "git"];

////////////////////////////////
//  Functions & Helpers

const isPlace = (placed: Placed): placed is Place => typeof placed !== "string";

function isNameChar(char: string): boolean {
	const code = char.charCodeAt(0);
	const digit = code >= 0x30 && code <= 0x39;
	const upper = code >= 0x41 && code <= 0x5a;
	const lower = code >= 0x61 && code <= 0x7a;
	return digit || upper || lower || char === "-" || char === "_" || char === ".";
}

/** Letters, digits, `-`, `_` and `.`, and no name of dots alone. */
function isName(text: string): boolean {
	if (text === "" || text === "." || text === "..") return false;
	for (const char of text) {
		if (!isNameChar(char)) return false;
	}
	return true;
}

/** A whole commit hash, in lowercase. */
export function isSha(text: string): boolean {
	if (text.length !== SHA_LENGTH) return false;
	for (const char of text) {
		const code = char.charCodeAt(0);
		const digit = code >= 0x30 && code <= 0x39;
		const hex = code >= 0x61 && code <= 0x66;
		if (!digit && !hex) return false;
	}
	return true;
}

/** `/` between parts, none empty. Undefined: it leaves its root. */
export function innerPath(parts: readonly string[]): string | undefined {
	const kept: string[] = [];
	for (const part of parts) {
		if (part === "" || part === ".") continue;
		if (part === "..") return undefined;
		kept.push(part);
	}
	return kept.join("/");
}

function withoutGit(repo: string): string {
	return repo.endsWith(".git") ? repo.slice(0, -".git".length) : repo;
}

/** A ref that is a whole commit hash pins the commit. */
function pinned(owner: string, repo: string, ref: string | undefined, path: string | undefined): Placed {
	if (!isName(owner) || !isName(repo)) return "noRepository";
	return {
		kind: "github",
		owner,
		repo,
		...(ref === undefined || ref === "" ? {} : isSha(ref) ? { sha: ref } : { ref }),
		...(path === undefined || path === "" ? {} : { path }),
	};
}

/** The parts of a GitHub page or raw file path, after the host. */
function fromGitHubPath(parts: readonly string[], raw: boolean): Placed {
	const [owner, name, ...rest] = parts;
	if (owner === undefined || name === undefined) return "noRepository";
	const repo = withoutGit(name);
	if (!raw && rest.length === 0) return pinned(owner, repo, undefined, undefined);
	// A page names `tree` or `blob` before its ref; a raw file does not.
	const [view, ...after] = raw ? ["blob", ...rest] : rest;
	if (view !== "tree" && view !== "blob") return "malformed";
	const [ref, ...inner] = after;
	if (ref === undefined) return "malformed";
	const folder = view === "blob" ? inner.slice(0, -1) : inner;
	// A manifest's folder is not the source's.
	const root = folder[folder.length - 1] === ".claude-plugin" ? folder.slice(0, -1) : folder;
	const path = innerPath(root);
	return path === undefined ? "outside" : pinned(owner, repo, ref, path);
}

function fromUrl(text: string): Placed {
	const after = text.slice(text.indexOf("://") + "://".length);
	let end = after.length;
	for (const stop of ["?", "#"]) {
		const at = after.indexOf(stop);
		if (at >= 0) end = Math.min(end, at);
	}
	const [host = "", ...parts] = after.slice(0, end).split("/");
	const named = asciiLower(host.slice(host.lastIndexOf("@") + 1));
	const kept = parts.filter((part) => part !== "");
	if (named === GITHUB || named === `www.${GITHUB}`) return fromGitHubPath(kept, false);
	if (named === GITHUB_RAW) return fromGitHubPath(kept, true);
	return "otherHost";
}

/** `git@host:owner/repo.git`. */
function fromRemote(text: string): Placed {
	const colon = text.indexOf(":");
	const host = asciiLower(text.slice(text.indexOf("@") + 1, colon));
	if (host !== GITHUB) return "otherHost";
	const [owner, name, ...rest] = text.slice(colon + 1).split("/");
	if (owner === undefined || name === undefined || rest.length > 0) return "noRepository";
	return pinned(owner, withoutGit(name), undefined, undefined);
}

function isLocal(text: string): boolean {
	if (text[0] === "/" || text[0] === "~" || text[0] === "\\") return true;
	if (text.startsWith("./") || text.startsWith("../") || text === "." || text === "..") return true;
	if (text.startsWith(".\\") || text.startsWith("..\\")) return true;
	// A drive.
	return text.length >= 3 && text[1] === ":" && (text[2] === "\\" || text[2] === "/") && isName(text[0] ?? "");
}

/** `owner/repo`, with `@ref` or `#ref`. */
function fromShort(text: string): Placed {
	let cut = text.length;
	for (const mark of ["@", "#"]) {
		const at = text.indexOf(mark);
		if (at >= 0) cut = Math.min(cut, at);
	}
	const parts = text.slice(0, cut).split("/");
	const [owner, repo] = parts;
	if (parts.length !== 2 || owner === undefined || repo === undefined) return "malformed";
	if (!isName(owner) || !isName(repo)) return "malformed";
	const ref = text.slice(cut + 1);
	return cut < text.length && ref === "" ? "malformed" : pinned(owner, repo, ref, undefined);
}

const isBlank = (char: string | undefined): boolean => char === " " || char === "\t" || char === "\n" || char === "\r";

function hasSpace(text: string): boolean {
	for (const char of text) {
		if (isBlank(char)) return true;
	}
	return false;
}

function unpadded(text: string): string {
	let [start, end] = [0, text.length];
	while (start < end && isBlank(text[start])) start += 1;
	while (end > start && isBlank(text[end - 1])) end -= 1;
	return text.slice(start, end);
}

/** What a pasted string names. A local path is taken as written. */
export function parseSource(pasted: string): Pasted {
	const text = unpadded(pasted);
	const refused = (reason: PlaceRefusal): Pasted => ({ kind: "refused", reason });
	const placed = (found: Placed): Pasted => (isPlace(found) ? { kind: "place", place: found } : refused(found));
	if (text === "") return refused("empty");
	if (isLocal(text)) return { kind: "place", place: { kind: "local", path: text } };
	if (hasSpace(text)) return refused("malformed");
	if (text.includes("://")) {
		const scheme = asciiLower(text.slice(0, text.indexOf("://")));
		return CLONED_OVER.includes(scheme) ? placed(fromUrl(text)) : refused("otherHost");
	}
	if (text.startsWith("git@") && text.includes(":")) return placed(fromRemote(text));
	const host = asciiLower(text.split("/")[0] ?? "");
	if (host === GITHUB || host === `www.${GITHUB}`) return placed(fromUrl(`https://${text}`));
	const at = text.indexOf("@");
	if (!text.includes("/") && at > 0) {
		const [plugin, marketplace] = [text.slice(0, at), text.slice(at + 1)];
		return isName(plugin) && isName(marketplace)
			? { kind: "listed", listed: { plugin, marketplace } }
			: refused("malformed");
	}
	return placed(fromShort(text));
}

/** A folder under a place. Undefined: it leaves the place. */
function within(at: Place, relative: string): Place | undefined {
	const inner = innerPath(relative.split("\\").join("/").split("/"));
	if (inner === undefined) return undefined;
	if (inner === "") return at;
	if (at.kind === "local") {
		const base = at.path.endsWith("/") || at.path.endsWith("\\") ? at.path.slice(0, -1) : at.path;
		return { kind: "local", path: `${base}/${inner}` };
	}
	return { ...at, path: at.path === undefined ? inner : `${at.path}/${inner}` };
}

/** A git URL of GitHub's, with the entry's own `ref`, `sha` and `path`. */
function fromGit(entry: Fields): Placed {
	const url = textField(entry, "url");
	if (url === null) return "malformed";
	const base = url.startsWith("git@") ? fromRemote(url) : url.includes("://") ? fromUrl(url) : "malformed";
	if (!isPlace(base) || base.kind !== "github") return base;
	const path = textField(entry, "path");
	const inner = path === null ? "" : innerPath(path.split("/"));
	if (inner === undefined) return "outside";
	const moved: GitHubPlace = { kind: "github", owner: base.owner, repo: base.repo };
	return pinned(moved.owner, moved.repo, textField(entry, "sha") ?? textField(entry, "ref") ?? base.ref, inner);
}

/** One listed plugin's `source`. */
function sourcePlace(source: unknown, at: Place, root: string): Placed {
	if (typeof source === "string") return within(at, `${root}/${source}`) ?? "outside";
	const entry = fieldsOf(source);
	if (entry === undefined) return "malformed";
	switch (textField(entry, "source")) {
		case "github": {
			const [owner, repo, ...rest] = (textField(entry, "repo") ?? "").split("/");
			if (owner === undefined || repo === undefined || rest.length > 0) return "noRepository";
			return pinned(owner, repo, textField(entry, "sha") ?? textField(entry, "ref") ?? undefined, undefined);
		}
		case "url":
		case "git-subdir":
			return fromGit(entry);
		case null:
			return "malformed";
		default:
			return "unsupported";
	}
}

/** An author as text: a name, or an object's `name`. */
function nameOf(value: unknown): string | undefined {
	if (typeof value === "string") return value;
	const fields = fieldsOf(value);
	return fields === undefined ? undefined : (textField(fields, "name") ?? undefined);
}

const optional = <K extends string>(key: K, value: string | null | undefined): { [P in K]?: string } =>
	(value === null || value === undefined ? {} : { [key]: value }) as { [P in K]?: string };

/**
 * The skills a listed plugin names, by folder under `skills`.
 * Undefined: it names none. Null: a list this does not read, or a skill kept elsewhere.
 */
function listedSkills(value: unknown): string[] | undefined | null {
	if (value === undefined || value === null) return undefined;
	if (!Array.isArray(value)) return null;
	const names: string[] = [];
	for (const item of value) {
		const [folder, name, ...rest] = typeof item === "string" ? (innerPath(item.split("/")) ?? "").split("/") : [];
		if (folder !== SKILLS_FOLDER || name === undefined || rest.length > 0) return null;
		if (!names.includes(name)) names.push(name);
	}
	return names;
}

/** A marketplace file read at `at`. Undefined: not one. */
export function readMarketplace(text: string, at: Place): Marketplace | undefined {
	const file = fieldsOf(parseJson(text));
	if (file === undefined) return undefined;
	const name = textField(file, "name");
	const listed = fieldOf(file, "plugins");
	if (name === null || name === "" || !Array.isArray(listed)) return undefined;
	const metadata = fieldsOf(fieldOf(file, "metadata"));
	const root = (metadata === undefined ? null : textField(metadata, "pluginRoot")) ?? "";
	const plugins: MarketPlugin[] = [];
	for (const item of listed) {
		const entry = fieldsOf(item);
		const plugin = entry === undefined ? null : textField(entry, "name");
		if (entry === undefined || plugin === null || plugin === "") return undefined;
		const placed = sourcePlace(fieldOf(entry, "source"), at, root);
		const skills = listedSkills(fieldOf(entry, "skills"));
		const held = skills === null ? "unsupported" : placed;
		plugins.push({
			name: plugin,
			...optional("description", textField(entry, "description")),
			...(isPlace(held) ? { place: held } : { refused: held }),
			...(isPlace(held) && skills ? { skills } : {}),
		});
	}
	return {
		name,
		owner: nameOf(fieldOf(file, "owner")) ?? "",
		...optional("description", textField(file, "description")),
		plugins,
	};
}

/** Undefined: not a plugin file. */
export function readPlugin(text: string): PluginManifest | undefined {
	const file = fieldsOf(parseJson(text));
	const name = file === undefined ? null : textField(file, "name");
	if (file === undefined || name === null || name === "") return undefined;
	return {
		name,
		...optional("version", textField(file, "version")),
		...optional("description", textField(file, "description")),
		...optional("author", nameOf(fieldOf(file, "author"))),
	};
}

/** A skill file's header and the text under it. Undefined: front matter that cannot be read. */
export function readSkill(text: string): { header: SkillHeader; body: string } | undefined {
	const matter = frontMatter(text);
	if (matter === undefined) return undefined;
	const field = (key: string): string | undefined => {
		const value = Object.hasOwn(matter.fields, key) ? matter.fields[key] : undefined;
		return typeof value === "string" && value !== "" ? value : undefined;
	};
	const listed = (key: string, split: string): string[] => {
		const value = Object.hasOwn(matter.fields, key) ? matter.fields[key] : undefined;
		const items = typeof value === "string" ? value.split(split) : (value ?? []);
		return items.map(collapsedLine).filter((item) => item !== "");
	};
	const modes = [...new Set(listed(MODE_KEY, ",").filter(isModeName))];
	const notice = listed(NOTICE_KEY, "\n");
	return {
		header: {
			...optional("name", field("name")),
			...optional("description", field("description")),
			...moded({ modes, notice }),
		},
		body: matter.body,
	};
}

/** A skill's modes and notice, each left out when empty. */
export function moded(skill: { modes?: readonly string[]; notice?: readonly string[] }): {
	modes?: string[];
	notice?: string[];
} {
	const { modes = [], notice = [] } = skill;
	return {
		...(modes.length === 0 ? {} : { modes: [...modes] }),
		...(notice.length === 0 ? {} : { notice: [...notice] }),
	};
}

/** Whether the files at a source's root make it that kind. */
export function holdsKind(files: readonly string[], what: SourceKind): boolean {
	if (what === "marketplace") return files.includes(MARKETPLACE_FILE);
	if (what === "plugin") return files.includes(PLUGIN_FILE) || skillFolders(files).length > 0;
	return files.includes(SKILL_FILE);
}

/** What a source is, by the files at its root. */
export function kindOf(files: readonly string[]): SourceKind | undefined {
	return SOURCE_KINDS.find((what) => holdsKind(files, what));
}

/** A plugin's skills by folder name, sorted. */
export function skillFolders(files: readonly string[]): string[] {
	const names: string[] = [];
	for (const file of files) {
		const [folder, name, leaf, ...rest] = file.split("/");
		if (folder === SKILLS_FOLDER && name !== undefined && leaf === SKILL_FILE && rest.length === 0)
			names.push(name);
	}
	return sortedTexts(names);
}
