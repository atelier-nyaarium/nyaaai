// Disk folder implementation.

import { lstat, mkdir, opendir, readFile, realpath, rename, rm, unlink, writeFile } from "node:fs/promises";
import path from "node:path";
import { type ResolvedIn, resolveIn } from "./paths";

////////////////////////////////
//  Interfaces & Types

export type EntryKind = "file" | "folder" | "link" | "other";

export interface FolderEntry {
	name: string;
	kind: EntryKind;
}

/** `notReal`: noncanonical path; `failed`: OS code. */
export type FolderFault =
	| { why: "notReal" | "missing" | "notFile" | "notFolder" | "exists" }
	| { why: "tooLarge"; bytes: number }
	| { why: "failed"; code: string };

export type FolderDone = { ok: true } | ({ ok: false } & FolderFault);

export type FolderRead = { ok: true; bytes: Uint8Array } | ({ ok: false } & FolderFault);

/** True past entry cap. */
export type FolderList = { ok: true; entries: FolderEntry[]; more: boolean } | ({ ok: false } & FolderFault);

/**
 * Real root-relative paths, `.` for the root. Every call but `resolve` answers `notReal` for any other.
 * A link swapped in before an open is not caught.
 */
export interface Folder {
	/** Real root path. */
	readonly root: string;
	resolve(raw: string): Promise<ResolvedIn>;
	read(file: string, maxBytes: number): Promise<FolderRead>;
	/** Overwrites existing files. */
	write(file: string, bytes: Uint8Array): Promise<FolderDone>;
	/** Exclusive; makes parents; `notFolder` for a file in the way, `notFile` for a folder at the path. */
	create(file: string, bytes: Uint8Array): Promise<FolderDone>;
	remove(file: string): Promise<FolderDone>;
	/** First max entries, in filesystem order. */
	list(folder: string, max: number): Promise<FolderList>;
	/** Exclusive; makes parents; `exists` for anything at the path. */
	makeFolder(folder: string): Promise<FolderDone>;
	/** A folder and all under it. Links are removed, not followed. Not the root. */
	removeTree(folder: string): Promise<FolderDone>;
	/** A file or a folder, within the root. `exists` for anything at `to`; its parent must be there. */
	rename(from: string, to: string): Promise<FolderDone>;
}

////////////////////////////////
//  Constants

/** The code of a call that would remove or move the root. */
const ROOT_KEPT = "EBUSY";

////////////////////////////////
//  Functions & Helpers

const codeOf = (error: unknown): string => (error as { code?: string }).code ?? "unknown";

const failed = (error: unknown): { ok: false } & FolderFault => {
	const code = codeOf(error);
	if (code === "ENOENT" || code === "ENOTDIR") return { ok: false, why: "missing" };
	return { ok: false, why: "failed", code };
};

/** Throws if root cannot resolve. */
export async function diskFolder(root: string): Promise<Folder> {
	const base = await realpath(root);
	// Absolute paths may name it. Keeps `..` for the links.
	const written = path.isAbsolute(root) ? root : `${process.cwd()}${path.sep}${root}`;
	const placed = async (file: string): Promise<string | undefined> => {
		const resolved = await resolveIn(base, file);
		if (!resolved.ok || resolved.path !== file) return undefined;
		return file === "." ? base : path.join(base, ...file.split("/"));
	};
	return {
		root: base,
		resolve: (raw) => resolveIn(written, raw),
		read: async (file, maxBytes) => {
			const at = await placed(file);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				const found = await lstat(at);
				if (!found.isFile()) return { ok: false, why: "notFile" };
				if (found.size > maxBytes) return { ok: false, why: "tooLarge", bytes: found.size };
				const bytes = await readFile(at);
				// File grew after stat.
				if (bytes.length > maxBytes) return { ok: false, why: "tooLarge", bytes: bytes.length };
				return { ok: true, bytes };
			} catch (error) {
				return failed(error);
			}
		},
		write: async (file, bytes) => {
			const at = await placed(file);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				if (!(await lstat(at)).isFile()) return { ok: false, why: "notFile" };
				await writeFile(at, bytes);
				return { ok: true };
			} catch (error) {
				return failed(error);
			}
		},
		create: async (file, bytes) => {
			const at = await placed(file);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				await mkdir(path.dirname(at), { recursive: true });
			} catch (error) {
				const code = codeOf(error);
				if (code === "EEXIST" || code === "ENOTDIR") return { ok: false, why: "notFolder" };
				return { ok: false, why: "failed", code };
			}
			try {
				await writeFile(at, bytes, { flag: "wx" });
				return { ok: true };
			} catch (error) {
				if (codeOf(error) !== "EEXIST") return failed(error);
				const there = await lstat(at).catch(() => undefined);
				return { ok: false, why: there?.isDirectory() === true ? "notFile" : "exists" };
			}
		},
		remove: async (file) => {
			const at = await placed(file);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				if (!(await lstat(at)).isFile()) return { ok: false, why: "notFile" };
				await unlink(at);
				return { ok: true };
			} catch (error) {
				return failed(error);
			}
		},
		list: async (folder, max) => {
			const at = await placed(folder);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				if (!(await lstat(at)).isDirectory()) return { ok: false, why: "notFolder" };
				const entries: FolderEntry[] = [];
				let more = false;
				// Stream to cap.
				for await (const entry of await opendir(at)) {
					if (entries.length === max) {
						more = true;
						break;
					}
					const kind = entry.isSymbolicLink()
						? "link"
						: entry.isDirectory()
							? "folder"
							: entry.isFile()
								? "file"
								: "other";
					entries.push({ name: entry.name, kind });
				}
				return { ok: true, entries, more };
			} catch (error) {
				return failed(error);
			}
		},
		makeFolder: async (folder) => {
			const at = await placed(folder);
			if (at === undefined) return { ok: false, why: "notReal" };
			try {
				// A file where a parent goes answers either code.
				const above = await mkdir(path.dirname(at), { recursive: true }).then(() => undefined, codeOf);
				if (above === "EEXIST" || above === "ENOTDIR") return { ok: false, why: "notFolder" };
				if (above !== undefined) return { ok: false, why: "failed", code: above };
				await mkdir(at);
				return { ok: true };
			} catch (error) {
				const code = codeOf(error);
				return code === "EEXIST" ? { ok: false, why: "exists" } : { ok: false, why: "failed", code };
			}
		},
		removeTree: async (folder) => {
			const at = await placed(folder);
			if (at === undefined) return { ok: false, why: "notReal" };
			if (folder === ".") return { ok: false, why: "failed", code: ROOT_KEPT };
			try {
				if (!(await lstat(at)).isDirectory()) return { ok: false, why: "notFolder" };
				await rm(at, { recursive: true });
				return { ok: true };
			} catch (error) {
				return failed(error);
			}
		},
		rename: async (from, to) => {
			const [source, target] = [await placed(from), await placed(to)];
			if (source === undefined || target === undefined) return { ok: false, why: "notReal" };
			if (from === "." || to === ".") return { ok: false, why: "failed", code: ROOT_KEPT };
			try {
				await lstat(source);
				if ((await lstat(target).catch(() => undefined)) !== undefined) return { ok: false, why: "exists" };
				await rename(source, target);
				return { ok: true };
			} catch (error) {
				const code = codeOf(error);
				// A folder that came to be there between the look and the move.
				return code === "ENOTEMPTY" || code === "EEXIST" ? { ok: false, why: "exists" } : failed(error);
			}
		},
	};
}
