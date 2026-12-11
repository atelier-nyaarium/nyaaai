// Held content: one folder per content hash, under a folder the host names.

import { sortedTexts } from "@nyaaai/contract/order";
import { sha256Hex } from "@nyaaai/contract/sha256";
import type { FetchRefusal, FetchRefused, StoreCaps } from "@nyaaai/contract/shapes/sources";
import { hasControl, utf8Bytes } from "@nyaaai/contract/text";
import type { Folder } from "@nyaaai/process/folder";
import { innerPath } from "./parse";

////////////////////////////////
//  Interfaces & Types

export interface SourceFile {
	/** Under the source's root, `/` between parts. */
	path: string;
	bytes: Uint8Array;
}

/** A file, or why the files end here. */
export type Incoming = SourceFile | FetchRefused;

export type Held = { ok: true; hash: string; files: string[] } | FetchRefused;

/** Sorted file paths. `more`: past the cap. */
export interface Listed {
	files: string[];
	more: boolean;
}

////////////////////////////////
//  Constants

const MIB = 1024 * 1024;

export const STORE_CAPS: StoreCaps = { files: 2000, fileBytes: 2 * MIB, totalBytes: 32 * MIB };

/** Folders no source's content takes in, at any depth. */
const LEFT_OUT = new Set([".git", "node_modules"]);

////////////////////////////////
//  Functions & Helpers

/** In a folder no source's content takes in. */
export const leftOut = (path: string): boolean => path.split("/").some((part) => LEFT_OUT.has(part));

/** A path a source may hold: whole, inside its root, and not left out. */
export function heldPath(path: string): boolean {
	if (path === "" || hasControl(path) || path.includes("\\") || innerPath(path.split("/")) !== path) return false;
	return !leftOut(path);
}

/** SHA-256 over a line per file, sorted: its path, a tab, its own SHA-256. */
export function treeHash(files: ReadonlyMap<string, string>): string {
	const lines = sortedTexts([...files].map(([path, hash]) => `${path}\t${hash}\n`));
	return sha256Hex(utf8Bytes(lines.join("")));
}

/** Every file under a folder, by level. Links and left-out folders are passed over. */
export async function listTree(folder: Folder, under: string, max: number): Promise<Listed | undefined> {
	const files: string[] = [];
	let level = [under];
	let seen = 0;
	while (level.length > 0) {
		const next: string[] = [];
		for (const at of level) {
			const listed = await folder.list(at, max - seen);
			if (!listed.ok) return undefined;
			if (listed.more) return { files: sortedTexts(files), more: true };
			seen += listed.entries.length;
			for (const entry of listed.entries) {
				const inner = at === "." ? entry.name : `${at}/${entry.name}`;
				if (entry.kind === "file") files.push(inner);
				else if (entry.kind === "folder" && !LEFT_OUT.has(entry.name)) next.push(inner);
			}
		}
		level = next;
	}
	return { files: sortedTexts(files), more: false };
}

export const refusal = (why: FetchRefusal, file?: string): FetchRefused => ({
	ok: false,
	why,
	...(file === undefined ? {} : { file }),
});

/**
 * Writes files under `temp`, a name no hash is, then names the folder by their tree hash.
 * A hash held before keeps its folder. Nothing is left under `temp`.
 */
export async function hold(
	store: Folder,
	temp: string,
	files: AsyncIterable<Incoming>,
	caps: StoreCaps = STORE_CAPS,
): Promise<Held> {
	const made = await store.makeFolder(temp);
	if (!made.ok) return refusal("failed");
	const refused = async (why: FetchRefusal, file?: string): Promise<Held> => {
		await store.removeTree(temp);
		return refusal(why, file);
	};
	const hashes = new Map<string, string>();
	let total = 0;
	try {
		for await (const item of files) {
			if ("why" in item) return refused(item.why, item.file);
			const { path, bytes } = item;
			if (!heldPath(path) || hashes.has(path)) return refused("badPath", path);
			if (hashes.size === caps.files) return refused("tooManyFiles");
			total += bytes.length;
			if (bytes.length > caps.fileBytes || total > caps.totalBytes) return refused("tooLarge", path);
			if (!(await store.create(`${temp}/${path}`, bytes)).ok) return refused("failed", path);
			hashes.set(path, sha256Hex(bytes));
		}
	} catch (error) {
		// A cancelled caller.
		await store.removeTree(temp);
		throw error;
	}
	if (hashes.size === 0) return refused("empty");
	const hash = treeHash(hashes);
	const held: Held = { ok: true, hash, files: sortedTexts([...hashes.keys()]) };
	const moved = await store.rename(temp, hash);
	if (moved.ok) return held;
	await store.removeTree(temp);
	return moved.why === "exists" ? held : refusal("failed");
}

/** A held folder's files and its tree hash as it is now. Undefined: not held, or not readable within the caps. */
export async function heldNow(
	store: Folder,
	hash: string,
	caps: StoreCaps = STORE_CAPS,
): Promise<{ files: string[]; hash: string } | undefined> {
	const listed = await listTree(store, hash, caps.files);
	if (listed === undefined || listed.more) return undefined;
	const hashes = new Map<string, string>();
	let total = 0;
	for (const at of listed.files) {
		const read = await store.read(at, caps.fileBytes);
		if (!read.ok) return undefined;
		total += read.bytes.length;
		if (total > caps.totalBytes) return undefined;
		hashes.set(at.slice(hash.length + 1), sha256Hex(read.bytes));
	}
	return { files: sortedTexts([...hashes.keys()]), hash: treeHash(hashes) };
}

/** Removes every folder of the store that `kept` does not name. */
export async function sweepStore(store: Folder, kept: ReadonlySet<string>, max: number): Promise<void> {
	const listed = await store.list(".", max);
	if (!listed.ok) return;
	for (const entry of listed.entries) {
		if (entry.kind === "folder" && !kept.has(entry.name)) await store.removeTree(entry.name);
	}
}
