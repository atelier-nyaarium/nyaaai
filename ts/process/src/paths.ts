// OS path resolution.

import { lstat, realpath, stat } from "node:fs/promises";
import path from "node:path";

////////////////////////////////
//  Interfaces & Types

/** Refusals: outside root, dangling link, missing-tail `..`, Windows alias, unreadable, or no root. */
export type Unresolved = "outside" | "dangling" | "up" | "alias" | "unreadable" | "noRoot";

export type ResolvedIn = { ok: true; path: string } | { ok: false; why: Unresolved };

////////////////////////////////
//  Constants

const WINDOWS = path.sep === "\\";

////////////////////////////////
//  Classes

export class PathRefused extends Error {
	constructor(readonly why: "dangling" | "up" | "alias") {
		super(`the path is refused: ${why}`);
		this.name = "PathRefused";
	}
}

////////////////////////////////
//  Functions & Helpers

/** Windows reads both separators. */
function partsOf(tail: string): string[] {
	const text = WINDOWS ? tail.replaceAll("/", path.sep) : tail;
	return text.split(path.sep).filter((part) => part !== "" && part !== ".");
}

function endsInSeparator(whole: string): boolean {
	return whole.endsWith(path.sep) || (WINDOWS && whole.endsWith("/"));
}

/** Windows trims dots/spaces; colons name streams. */
function aliased(part: string): boolean {
	return part.endsWith(".") || part.endsWith(" ") || part.includes(":");
}

const present = (target: string): Promise<boolean> =>
	lstat(target).then(
		() => true,
		() => false,
	);

/**
 * Real path, missing tail as written. Follows each link before `..`.
 * Dangling links, missing-tail `..` and Windows aliases throw.
 */
export async function resolvedPath(target: string): Promise<string> {
	if (target === "") throw new Error("an empty path names nothing");
	const whole = path.isAbsolute(target) ? target : `${process.cwd()}${path.sep}${target}`;
	const { root } = path.parse(whole);
	const parts = partsOf(whole.slice(root.length));
	// Trailing slash requires directory.
	const folderOnly = endsInSeparator(whole);
	let held = await realpath(root);
	for (const [at, part] of parts.entries()) {
		if (part === "..") {
			if (!(await stat(held)).isDirectory()) throw new Error(`${held} is not a folder`);
			held = path.dirname(held);
			continue;
		}
		if (WINDOWS && part.includes(":")) throw new PathRefused("alias");
		const next = path.join(held, part);
		try {
			held = await realpath(next);
		} catch (error) {
			const { code } = error as { code?: string };
			// Files have no children.
			if (code !== "ENOENT" && code !== "ENOTDIR") throw error;
			// Dangling link.
			if (await present(next)) throw new PathRefused("dangling");
			const rest = parts.slice(at);
			if (rest.includes("..")) throw new PathRefused("up");
			if (WINDOWS && rest.some(aliased)) throw new PathRefused("alias");
			return path.join(held, ...rest);
		}
	}
	if (folderOnly && !(await stat(held)).isDirectory()) throw new Error(`${held} is not a folder`);
	return held;
}

const staysUnder = (relative: string): boolean =>
	!(relative === ".." || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative));

/** Resolves before containment. */
export async function isInside(child: string, parent: string): Promise<boolean> {
	return staysUnder(path.relative(await resolvedPath(parent), await resolvedPath(child)));
}

/** Real root-relative path, `.` for the root. Leaving the root as written is `outside` before any read. */
export async function resolveIn(root: string, raw: string): Promise<ResolvedIn> {
	let base: string;
	try {
		base = await realpath(root);
	} catch {
		return { ok: false, why: "noRoot" };
	}
	const written = path.resolve(base, raw);
	if (!staysUnder(path.relative(base, written)) && !staysUnder(path.relative(path.resolve(root), written))) {
		return { ok: false, why: "outside" };
	}
	// Keep `..` for link resolution.
	const target = path.isAbsolute(raw) ? raw : `${base}${path.sep}${raw}`;
	let real: string;
	try {
		real = await resolvedPath(target);
	} catch (error) {
		return { ok: false, why: error instanceof PathRefused ? error.why : "unreadable" };
	}
	const relative = path.relative(base, real);
	if (!staysUnder(relative)) return { ok: false, why: "outside" };
	return { ok: true, path: relative === "" ? "." : relative.split(path.sep).join("/") };
}
