// Windows launch lines and shells.

import { sortedTexts } from "@nyaaai/contract/order";
import { asciiLower, lastIndexOfText } from "@nyaaai/contract/text";

////////////////////////////////
//  Interfaces & Types

/** What starts a Windows program. */
export interface LaunchLine {
	program: string;
	args: string[];
	/** Arguments reach Windows as written. */
	verbatim?: true;
}

/** The shell that runs a command line. */
export interface Shell {
	name: "bash" | "PowerShell";
	program: string;
	args: string[];
}

////////////////////////////////
//  Constants

/** Escaped before cmd.exe. */
const META = '()][%!^"`<>&|;, *?';

////////////////////////////////
//  Functions & Helpers

/** A caret before each cmd.exe metacharacter. */
function cmdEscape(text: string): string {
	let out = "";
	for (const char of text) out += META.includes(char) ? `^${char}` : char;
	return out;
}

/** Backslashes before a quote doubled, then the quote escaped. */
function quoted(arg: string): string {
	let out = '"';
	let at = 0;
	while (at < arg.length) {
		const char = arg[at] as string;
		if (char === "\\") {
			let end = at;
			while (end < arg.length && arg[end] === "\\") end += 1;
			const run = arg.slice(at, end);
			if (end >= arg.length) out += run + run;
			else if (arg[end] === '"') {
				out += `${run}${run}\\"`;
				end += 1;
			} else out += run;
			at = end;
			continue;
		}
		out += char === '"' ? '\\"' : char;
		at += 1;
	}
	return `${out}"`;
}

/** A `.cmd` or `.bat` name. */
function shim(program: string): boolean {
	const end = program.length;
	if (end < 4 || program[end - 4] !== ".") return false;
	const ext = asciiLower(program.slice(end - 3));
	return ext === "cmd" || ext === "bat";
}

const bash = (file: string): Shell => ({ name: "bash", program: file, args: ["-c"] });

/** A trailing separator dropped. */
const strip = (folder: string): string => (folder.endsWith("\\") ? folder.slice(0, -1) : folder);

const join = (folder: string, rest: string): string => `${strip(folder)}\\${rest}`;

/** `/` read as `\`, ASCII case ignored, a trailing separator dropped. */
function flat(text: string): string {
	let lowered = "";
	for (const char of text) lowered += char === "/" ? "\\" : char;
	const out = asciiLower(lowered);
	return out.endsWith("\\") ? out.slice(0, -1) : out;
}

/** One folder is the other, or lies below it. */
function under(entry: string, root: string): boolean {
	const one = flat(entry);
	const two = flat(root);
	return one === two || (one.startsWith(two) && one[two.length] === "\\");
}

////////////////////////////////
//  Functions

/** An argument for cmd.exe, quoted and escaped twice. */
export function cmdArgument(arg: string): string {
	return cmdEscape(cmdEscape(quoted(arg)));
}

/** A shim runs through cmd.exe; anything else as given. */
export function launchLine(program: string, args: readonly string[], windows: boolean, comSpec: string): LaunchLine {
	if (!windows || !shim(program)) return { program, args: [...args] };
	const line = [cmdEscape(program), ...args.map((each) => cmdArgument(each))].join(" ");
	return { program: comSpec, args: ["/d", "/s", "/c", `"${line}"`], verbatim: true };
}

/** Which shell runs a command line on Windows. */
export async function windowsShell(
	env: Readonly<Record<string, string>>,
	exists: (file: string) => Promise<boolean>,
	preferred?: string,
): Promise<Shell> {
	const value = (name: string): string | undefined => {
		const wanted = asciiLower(name);
		for (const key of sortedTexts(Object.keys(env))) {
			if (asciiLower(key) === wanted) return env[key];
		}
		return undefined;
	};
	const entries = (): string[] => {
		const held = value("PATH");
		if (held === undefined) return [];
		return held.split(";").filter((entry) => entry !== "");
	};

	if (preferred !== undefined && (await exists(preferred))) return bash(preferred);

	const folders: Array<[string, string]> = [
		["ProgramFiles", "Git\\bin\\bash.exe"],
		["ProgramFiles(x86)", "Git\\bin\\bash.exe"],
		["LOCALAPPDATA", "Programs\\Git\\bin\\bash.exe"],
	];
	for (const [name, rest] of folders) {
		const folder = value(name);
		if (folder === undefined) continue;
		const file = join(folder, rest);
		if (await exists(file)) return bash(file);
	}

	const path = entries();
	for (const entry of path) {
		const folder = strip(entry);
		if (!(await exists(join(folder, "git.exe")))) continue;
		const cut = lastIndexOfText(folder, "\\");
		const parent = cut < 0 ? "" : folder.slice(0, cut);
		const file = join(parent, "bin\\bash.exe");
		if (await exists(file)) return bash(file);
	}

	const root = value("SystemRoot");
	const apps = value("LOCALAPPDATA");
	const blocked = (entry: string): boolean => {
		if (root !== undefined && under(entry, root)) return true;
		return apps !== undefined && under(entry, join(apps, "Microsoft\\WindowsApps"));
	};
	for (const entry of path) {
		const folder = strip(entry);
		const file = join(folder, "bash.exe");
		if (!(await exists(file)) || blocked(folder)) continue;
		return bash(file);
	}

	return {
		name: "PowerShell",
		program:
			root === undefined ? "powershell.exe" : join(root, "System32\\WindowsPowerShell\\v1.0\\powershell.exe"),
		args: ["-NoProfile", "-NonInteractive", "-Command"],
	};
}
