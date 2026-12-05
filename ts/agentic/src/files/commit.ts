// Locked order: read, rule, write.

import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import type { Folder, FolderFault } from "@nyaaai/process/folder";
import type { PathLocks } from "@nyaaai/process/locks";
import { FILE_REFUSALS } from "./refusals";
import { creation, type Ruled } from "./rules";
import type { SeenView } from "./seen";
import { ABSENT, decode, encode, type Image, type Imaged, MAX_FILE_BYTES } from "./text";

////////////////////////////////
//  Interfaces & Types

/** Real root-relative path. */
export type FileAct =
	| { kind: "write"; file: string; compose(before: Image): Ruled }
	| { kind: "create"; file: string; text: string }
	| { kind: "delete"; file: string; check(before: Image): ToolFailure | undefined };

/** Image and view after the act; `touched` means the write may be partial. */
export type Committed = { ok: true; image: Image; view?: SeenView } | { ok: false; error: ToolFailure; touched?: true };

export interface CommitPorts {
	folder: Folder;
	locks: Pick<PathLocks, "hold">;
	/** Default `MAX_FILE_BYTES`. */
	maxBytes?: number;
}

////////////////////////////////
//  Functions & Helpers

/** Model-facing folder fault. */
export function faultRefusal(file: string, fault: FolderFault, maxBytes: number): ToolFailure {
	switch (fault.why) {
		case "missing":
			return FILE_REFUSALS.missing(file);
		case "notFile":
			return FILE_REFUSALS.notFile(file);
		case "notFolder":
			return FILE_REFUSALS.notFolder(file);
		case "exists":
			return FILE_REFUSALS.exists(file);
		case "tooLarge":
			return FILE_REFUSALS.tooLarge(file, fault.bytes, maxBytes);
		case "notReal":
			return FILE_REFUSALS.outsideRoot(file);
		case "failed":
			return FILE_REFUSALS.ioFailed(file, fault.code);
	}
}

/** Filesystem failures may leave partial writes. */
function unlanded(file: string, fault: FolderFault, maxBytes: number): Committed {
	const error = faultRefusal(file, fault, maxBytes);
	return fault.why === "failed" ? { ok: false, error, touched: true } : { ok: false, error };
}

function parentOf(file: string): string {
	const cut = file.lastIndexOf("/");
	return cut < 0 ? "." : file.slice(0, cut);
}

/** Missing means absent. */
async function before(folder: Folder, file: string, maxBytes: number): Promise<Imaged> {
	const read = await folder.read(file, maxBytes);
	if (read.ok) return decode(file, read.bytes, maxBytes);
	if (read.why === "missing") return { ok: true, image: ABSENT };
	return { ok: false, error: faultRefusal(file, read, maxBytes) };
}

async function land(folder: Folder, act: FileAct, maxBytes: number): Promise<Committed> {
	if (act.kind === "create") {
		const made = creation(act, maxBytes);
		if (!made.ok) return made;
		const done = await folder.create(act.file, encode(made.image));
		if (done.ok) return made;
		// Refuse the parent folder.
		if (done.why === "notFolder") return { ok: false, error: FILE_REFUSALS.notFolder(parentOf(act.file)) };
		return unlanded(act.file, done, maxBytes);
	}
	const held = await before(folder, act.file, maxBytes);
	if (!held.ok) return held;
	if (act.kind === "delete") {
		const refused = act.check(held.image);
		if (refused !== undefined) return { ok: false, error: refused };
		const done = await folder.remove(act.file);
		return done.ok ? { ok: true, image: ABSENT } : { ok: false, error: faultRefusal(act.file, done, maxBytes) };
	}
	const ruled = act.compose(held.image);
	if (!ruled.ok) return ruled;
	const done = await folder.write(act.file, encode(ruled.image));
	return done.ok ? ruled : unlanded(act.file, done, maxBytes);
}

/** Same-file acts are FIFO; throws when cancelled before landing. */
export function commit(ports: CommitPorts, act: FileAct, signal?: AbortSignal): Promise<Committed> {
	const maxBytes = ports.maxBytes ?? MAX_FILE_BYTES;
	const at = act.file === "." ? ports.folder.root : `${ports.folder.root}/${act.file}`;
	return ports.locks.hold([at], () => {
		signal?.throwIfAborted();
		return land(ports.folder, act, maxBytes);
	});
}
