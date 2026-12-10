// Shells and command lines.

import { stat } from "node:fs/promises";

////////////////////////////////
//  Interfaces & Types

/** What runs a command line. */
export interface Shell {
	name: string;
	program: string;
	/** Before the command line. */
	args: readonly string[];
}

////////////////////////////////
//  Constants

const PLAIN = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_./:,@+";

const SH: Shell = { name: "sh", program: "/bin/sh", args: ["-c"] };

////////////////////////////////
//  Functions & Helpers

function quoted(text: string): string {
	if (text !== "" && [...text].every((char) => PLAIN.includes(char))) return text;
	return `'${text.replaceAll("'", "'\\''")}'`;
}

/** A file with an execute bit. */
async function runnable(file: string): Promise<boolean> {
	const found = await stat(file).catch(() => null);
	return found?.isFile() === true && (found.mode & 0o111) !== 0;
}

////////////////////////////////
//  Functions

/** For a POSIX shell. */
export function shellLine(program: string, args: readonly string[], cwd?: string): string {
	const command = [program, ...args].map(quoted).join(" ");
	if (cwd === undefined) return command;
	// `cd` reads a dash as an option.
	return `cd ${quoted(cwd.startsWith("-") ? `./${cwd}` : cwd)} && ${command}`;
}

/** `bash` on `PATH`, else `sh`. POSIX. */
export async function findShell(env: Readonly<Record<string, string | undefined>>): Promise<Shell> {
	for (const folder of (env["PATH"] ?? "").split(":")) {
		// An empty entry is the working folder.
		if (folder === "" || !folder.startsWith("/")) continue;
		const program = `${folder.endsWith("/") ? folder.slice(0, -1) : folder}/bash`;
		if (await runnable(program)) return { name: "bash", program, args: ["-c"] };
	}
	return SH;
}
