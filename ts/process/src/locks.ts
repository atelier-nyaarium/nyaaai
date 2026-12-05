// Process-wide file locks.

import path from "node:path";
import { resolvedPath } from "./paths";

////////////////////////////////
//  Constants

/** Cross-folder real-path locks. */
const held = new Map<string, Promise<void>>();

/** FIFO lock acquisition. */
let asked: Promise<unknown> = Promise.resolve();

////////////////////////////////
//  Functions & Helpers

/** Unresolved paths lock as spelled; exclusive create settles case aliases. */
const lockKey = (file: string): Promise<string> => resolvedPath(file).catch(() => path.resolve(file));

////////////////////////////////
//  Classes

/** Non-reentrant; reacquiring deadlocks. */
export class PathLocks {
	async hold<T>(files: readonly string[], work: () => Promise<T>): Promise<T> {
		const named = asked.then(() => Promise.all(files.map(lockKey)));
		asked = named;
		const unique = [...new Set(await named)];
		const previous = unique.map((file) => held.get(file) ?? Promise.resolve());
		let release = () => {};
		const done = new Promise<void>((resolve) => {
			release = resolve;
		});
		for (const file of unique) held.set(file, done);
		await Promise.all(previous);
		try {
			return await work();
		} finally {
			release();
			for (const file of unique) if (held.get(file) === done) held.delete(file);
		}
	}
}
