// A conversation in one file: a snapshot, then a line for each event. For a file with one writer.

import { constants, open, readFile, rename } from "node:fs/promises";
import { parseJson, stringifyJson } from "@nyaaai/contract/json";
import { decodeText } from "@nyaaai/contract/shape";
import { Thread } from "@nyaaai/contract/shapes/thread";
import type { Replayed, ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import { replay } from "./apply";

////////////////////////////////
//  Functions & Helpers

/** Null when there is no file. */
export async function readThreadFile(path: string): Promise<Replayed | null> {
	let text: string;
	try {
		text = await readFile(path, "utf8");
	} catch (error) {
		if ((error as { code?: string }).code === "ENOENT") return null;
		throw error;
	}
	const [first = "", ...lines] = text.split("\n");
	const thread = decodeText(Thread, first);
	if (!thread.ok) throw new Error(`${path} holds no conversation`);
	return replay(
		thread.value,
		lines.map((line) => parseJson(line) ?? null),
	);
}

/** A write cut short stays on its own line, which a read skips. */
export async function appendThreadFile(path: string, event: ThreadEvent): Promise<void> {
	const file = await open(path, constants.O_WRONLY | constants.O_APPEND);
	try {
		await file.appendFile(`\n${stringifyJson(event)}`);
		await file.sync();
	} finally {
		await file.close();
	}
}

/** Replaces the file, its events included. */
export async function writeThreadFile(path: string, thread: Thread): Promise<void> {
	const next = `${path}.next`;
	const file = await open(next, "w", 0o600);
	try {
		await file.writeFile(stringifyJson(thread));
		await file.sync();
	} finally {
		await file.close();
	}
	await rename(next, path);
}
