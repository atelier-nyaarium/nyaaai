import { compareText } from "@nyaaai/contract/order";
import type { Folder, FolderEntry } from "@nyaaai/process/folder";
import { nameMatcher } from "./glob";

////////////////////////////////
//  Interfaces & Types

/** Plain: readable and writable; redact: name only; omit: hidden. */
export type FileClass = "plain" | "redact" | "omit";

export interface WalkPorts {
	folder: Pick<Folder, "list">;
	/** Paths to skip; a skipped folder is not entered. */
	ignored?(paths: readonly string[]): Promise<ReadonlySet<string>>;
	/** Missing answers redact; absent classifier means plain. */
	classify?(files: readonly string[]): Promise<ReadonlyMap<string, FileClass>>;
	/** Entry cap; default `WALK_ENTRIES`. */
	maxEntries?: number;
}

export interface WalkOptions {
	intoGit: boolean;
	signal?: AbortSignal;
}

export interface Walked {
	/** Real root-relative path. */
	file: string;
	/** Redacted files stay unopened. */
	sealed: boolean;
}

export interface Found {
	files: string[];
	/** More matches or incomplete walk. */
	truncated?: true;
}

////////////////////////////////
//  Constants

export const WALK_ENTRIES = 50_000;

export const FIND_FILES = 200;

const NEVER_ENTERED: ReadonlySet<string> = new Set(["node_modules"]);

const GIT = ".git";

const NONE: ReadonlySet<string> = new Set();

////////////////////////////////
//  Functions & Helpers

const joined = (folder: string, name: string): string => (folder === "." ? name : `${folder}/${name}`);

const byName = (left: FolderEntry, right: FolderEntry): number => compareText(left.name, right.name);

export const namesGit = (path: string): boolean => path.split("/").includes(GIT);

export async function classesOf(
	ports: Pick<WalkPorts, "classify">,
	files: readonly string[],
): Promise<(file: string) => FileClass> {
	if (ports.classify === undefined || files.length === 0) return () => "plain";
	const classes = await ports.classify(files);
	return (file) => classes.get(file) ?? "redact";
}

/** Per-level: files precede child folders; names sort per folder; visitor false stops; skips links and `node_modules`; `.git` is opt-in; false on cap or cancel. */
export async function walk(
	ports: WalkPorts,
	under: string,
	options: WalkOptions,
	visit: (walked: Walked) => boolean,
): Promise<boolean> {
	const max = ports.maxEntries ?? WALK_ENTRIES;
	let entries = 0;
	let complete = true;
	let level = [under];
	while (level.length > 0 && complete) {
		const folders: string[] = [];
		const files: string[] = [];
		for (const folder of level) {
			if (options.signal?.aborted === true) return false;
			const listed = await ports.folder.list(folder, max - entries);
			// May vanish or become a link after listing.
			if (!listed.ok) continue;
			entries += listed.entries.length;
			for (const entry of [...listed.entries].sort(byName)) {
				const at = joined(folder, entry.name);
				if (entry.kind === "file") files.push(at);
				else if (entry.kind !== "folder" || NEVER_ENTERED.has(entry.name)) continue;
				else if (entry.name !== GIT || options.intoGit) folders.push(at);
			}
			if (listed.more) {
				complete = false;
				break;
			}
		}
		const named = [...folders, ...files];
		const out = named.length === 0 || ports.ignored === undefined ? NONE : await ports.ignored(named);
		const kept = files.filter((file) => !out.has(file));
		const classOf = await classesOf(ports, kept);
		for (const file of kept) {
			const held = classOf(file);
			if (held !== "omit" && !visit({ file, sealed: held === "redact" })) return complete;
		}
		level = folders.filter((folder) => !out.has(folder));
	}
	return complete;
}

/** Includes sealed files; patterns naming `.git` enter it. */
export async function find(
	ports: WalkPorts & { maxFiles?: number },
	pattern: string,
	under: string,
	signal?: AbortSignal,
): Promise<Found> {
	const matches = nameMatcher(pattern);
	const max = ports.maxFiles ?? FIND_FILES;
	const files: string[] = [];
	let full = false;
	const options = { intoGit: namesGit(pattern), ...(signal === undefined ? {} : { signal }) };
	const complete = await walk(ports, under, options, ({ file }) => {
		if (!matches(file)) return true;
		full = files.length === max;
		if (!full) files.push(file);
		return !full;
	});
	return full || !complete ? { files, truncated: true } : { files };
}
