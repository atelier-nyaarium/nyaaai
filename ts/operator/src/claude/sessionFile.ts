// Session file ports.

import { createReadStream } from "node:fs";
import { type FileHandle, lstat, mkdir, open, rename, rm } from "node:fs/promises";
import path from "node:path";
import { randomIds } from "@nyaaai/contract/id";
import { systemClock } from "@nyaaai/contract/time";
import { isInside } from "@nyaaai/process/paths";
import type { Summarizer } from "./sessionCut";
import { isFileName } from "./sessionRow";
import type { ClonePorts } from "./sessionSummary";

////////////////////////////////
//  Interfaces & Types

export interface FileCutOptions {
	source: string;
	/** Directory for built sessions. */
	out: string;
	cliVersion: string;
	/** Output stays outside. */
	keepOutOf?: string;
	summarize?: Summarizer;
}

////////////////////////////////
//  Constants

const READ_CHUNK_BYTES = 1 << 20;
const WRITE_CHUNK_CHARS = 1 << 20;

/** Ends the name of a session file not yet whole. */
const WRITING = ".writing";
const LF = 0x0a;

////////////////////////////////
//  Functions & Helpers

/** Replaces bad bytes; retains BOM. */
const decoder = () => new TextDecoder("utf-8", { ignoreBOM: true });

/** LF rows; drops incomplete tails. */
export function* linesOf(bytes: Uint8Array): Generator<string> {
	const text = decoder();
	let from = 0;
	for (let at = bytes.indexOf(LF, from); at >= 0; at = bytes.indexOf(LF, from)) {
		yield text.decode(bytes.subarray(from, at));
		from = at + 1;
	}
}

/** LF rows; drops incomplete tails. */
export async function* sessionLines(file: string, chunkBytes = READ_CHUNK_BYTES): AsyncGenerator<string> {
	const text = decoder();
	let rest: Uint8Array[] = [];
	const chunks: AsyncIterable<Uint8Array> = createReadStream(file, { highWaterMark: chunkBytes });
	for await (const chunk of chunks) {
		let from = 0;
		for (let at = chunk.indexOf(LF, from); at >= 0; at = chunk.indexOf(LF, from)) {
			const piece = chunk.subarray(from, at);
			yield text.decode(rest.length > 0 ? Buffer.concat([...rest, piece]) : piece);
			rest = [];
			from = at + 1;
		}
		if (from < chunk.length) rest.push(chunk.subarray(from));
	}
}

export function builtFile(out: string, sessionId: string): string {
	if (!isFileName(sessionId)) throw new Error("the session id is not a file name");
	return path.join(out, `${sessionId}.jsonl`);
}

/** One write may take only a part. */
async function writeAll(file: FileHandle, text: string): Promise<void> {
	let left = Buffer.from(text);
	while (left.length > 0) {
		const { bytesWritten } = await file.write(left);
		if (bytesWritten === 0) throw new Error("the session file takes no more bytes");
		left = left.subarray(bytesWritten);
	}
}

/** Each line and its LF. */
export async function writeLines(file: FileHandle, lines: AsyncIterable<string>): Promise<void> {
	let held = "";
	for await (const line of lines) {
		held += `${line}\n`;
		if (held.length < WRITE_CHUNK_CHARS) continue;
		await writeAll(file, held);
		held = "";
	}
	await writeAll(file, held);
}

export function fileCutPorts(options: FileCutOptions): Omit<ClonePorts, "compact"> {
	return {
		read: () => sessionLines(options.source),
		sourcePath: options.source,
		create: async (sessionId, lines) => {
			const kept = options.keepOutOf;
			if (kept !== undefined && (await isInside(options.out, kept))) {
				throw new Error(`${options.out} is inside ${kept}`);
			}
			await mkdir(options.out, { recursive: true });
			const target = builtFile(options.out, sessionId);
			if ((await lstat(target).catch(() => undefined)) !== undefined) throw new Error(`${target} is there`);
			// Written beside its name first: a crash partway leaves no session to list.
			const temp = `${target}${WRITING}`;
			const file = await open(temp, "wx", 0o600);
			try {
				await writeLines(file, lines);
				await file.close();
				await rename(temp, target);
			} catch (error) {
				await file.close().catch(() => {});
				await rm(temp, { force: true });
				throw error;
			}
		},
		builtPath: (sessionId) => builtFile(options.out, sessionId),
		readBuilt: (sessionId) => sessionLines(builtFile(options.out, sessionId)),
		discard: async (sessionId) => {
			const file = builtFile(options.out, sessionId);
			// A session the CLI ran may have a folder beside its file.
			await rm(file.slice(0, -path.extname(file).length), { recursive: true, force: true });
			await rm(file);
		},
		ids: randomIds,
		clock: systemClock,
		cliVersion: async () => options.cliVersion,
		...(options.summarize ? { summarize: options.summarize } : {}),
	};
}
