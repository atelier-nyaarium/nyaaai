// The lock as a file. For a file one process changes at a time.

import { open, readFile, rename } from "node:fs/promises";
import { canonicalJson } from "@nyaaai/contract/json";
import { decodeText } from "@nyaaai/contract/shape";
import { Lock } from "@nyaaai/contract/shapes/sources";
import { emptyLock, soundLock } from "./lock";

////////////////////////////////
//  Functions & Helpers

/** One text for one lock, however it was changed. */
export const lockText = (lock: Lock): string => canonicalJson(lock);

/** Undefined: not a lock, or one the changes here would not have made. */
export function lockOf(text: string): Lock | undefined {
	const read = decodeText(Lock, text);
	return read.ok && soundLock(read.value) ? read.value : undefined;
}

/** The empty lock when there is no file. `invalid`: a file that is not a lock. */
export async function readLockFile(path: string): Promise<Lock | "invalid"> {
	let text: string;
	try {
		text = await readFile(path, "utf8");
	} catch (error) {
		if ((error as { code?: string }).code === "ENOENT") return emptyLock();
		throw error;
	}
	return lockOf(text) ?? "invalid";
}

/** Replaces the file. Its folder is there. */
export async function writeLockFile(path: string, lock: Lock): Promise<void> {
	const next = `${path}.next`;
	const file = await open(next, "w", 0o600);
	try {
		await file.writeFile(lockText(lock));
		await file.sync();
	} finally {
		await file.close();
	}
	await rename(next, path);
}
