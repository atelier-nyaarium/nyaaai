// A source's files read from where they are, and held under their hash.

import type { FetchedSource, FetchRefused, Place, SourceKind, StoreCaps } from "@nyaaai/contract/shapes/sources";
import type { Folder } from "@nyaaai/process/folder";
import { holdsKind, kindOf, MARKETPLACE_FILE } from "./parse";
import { hold, type Incoming, listTree, refusal, type SourceFile, STORE_CAPS } from "./store";

////////////////////////////////
//  Interfaces & Types

export type ReadFile = { ok: true; bytes: Uint8Array } | FetchRefused;

export type ListedFiles = { ok: true; files: string[] } | FetchRefused;

/** A source's files, wherever they are. Paths are under the source's root. */
export interface Reader {
	/** The commit read, where there is one. */
	sha?: string;
	/** `missing` for no file there. */
	read(path: string, maxBytes: number): Promise<ReadFile>;
	/** Every file. `tooManyFiles` past `max`. */
	list(max: number): Promise<ListedFiles>;
}

export interface StorePorts {
	/** Where content is held. */
	store: Folder;
	/** A folder name no other fetch into the store uses. */
	temp(): string;
}

export interface LocalPorts extends StorePorts {
	/** The folder at a local place's path. Undefined: none there. */
	open(path: string): Promise<Folder | undefined>;
}

export type Fetched = FetchedSource | FetchRefused;

interface Wanted {
	what: SourceKind;
	files: AsyncIterable<Incoming>;
}

////////////////////////////////
//  Functions & Helpers

export function localReader(folder: Folder): Reader {
	return {
		read: async (path, maxBytes) => {
			const read = await folder.read(path, maxBytes);
			if (read.ok) return read;
			return refusal(read.why === "missing" || read.why === "tooLarge" ? read.why : "unreadable", path);
		},
		list: async (max) => {
			const listed = await listTree(folder, ".", max);
			if (listed === undefined) return refusal("unreadable");
			return listed.more ? refusal("tooManyFiles") : { ok: true, files: listed.files };
		},
	};
}

async function* one(file: SourceFile): AsyncIterable<Incoming> {
	yield file;
}

/** Each listed file as it is read. A read that fails ends them. */
async function* each(reader: Reader, paths: readonly string[], caps: StoreCaps): AsyncIterable<Incoming> {
	for (const path of paths) {
		const read = await reader.read(path, caps.fileBytes);
		if (!read.ok) {
			yield refusal(read.why === "missing" ? "unreadable" : read.why, path);
			return;
		}
		yield { path, bytes: read.bytes };
	}
}

/** What a source is, and the files of it to hold. A marketplace is its one file, read with no listing. */
async function wanted(reader: Reader, as: SourceKind | undefined, caps: StoreCaps): Promise<Wanted | FetchRefused> {
	if (as === undefined || as === "marketplace") {
		const listing = await reader.read(MARKETPLACE_FILE, caps.fileBytes);
		if (listing.ok) return { what: "marketplace", files: one({ path: MARKETPLACE_FILE, bytes: listing.bytes }) };
		if (listing.why !== "missing") return listing;
		if (as === "marketplace") return refusal("notSource");
	}
	const listed = await reader.list(caps.files);
	if (!listed.ok) return listed;
	const what = as ?? kindOf(listed.files);
	if (what === undefined || !holdsKind(listed.files, what)) return refusal("notSource");
	return { what, files: each(reader, listed.files, caps) };
}

/** `as`: the kind the source must be. With none, it is the first kind its files make it. */
export async function fetchFrom(
	reader: Reader,
	ports: StorePorts,
	as?: SourceKind,
	caps: StoreCaps = STORE_CAPS,
): Promise<Fetched> {
	const taken = await wanted(reader, as, caps);
	if ("why" in taken) return taken;
	const held = await hold(ports.store, ports.temp(), taken.files, caps);
	if (!held.ok) return held;
	return { ...held, what: taken.what, ...(reader.sha === undefined ? {} : { sha: reader.sha }) };
}

export async function fetchLocal(
	ports: LocalPorts,
	place: Extract<Place, { kind: "local" }>,
	as?: SourceKind,
	caps: StoreCaps = STORE_CAPS,
): Promise<Fetched> {
	const folder = await ports.open(place.path);
	return folder === undefined ? refusal("missing") : fetchFrom(localReader(folder), ports, as, caps);
}
