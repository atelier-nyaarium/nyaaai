// Processes a crashed host left behind.

import { execFile } from "node:child_process";
import { readdir, readFile } from "node:fs/promises";
import { integerOfText, numberText } from "@nyaaai/contract/number";
import { indexOfText, isSpace, lastIndexOfText, sliceText } from "@nyaaai/contract/text";
import { signalGroup } from "./spawn";

////////////////////////////////
//  Interfaces & Types

/** One host instance. */
export interface OwnerIdentity {
	ownerId: string;
	pid: number;
	/** Process creation stamp. */
	created: string;
	generation: number;
}

/** A process a journal records. */
export interface SavedProcess {
	marker: string;
	/** Absent until bound. */
	pid?: number;
	/** Process creation stamp. */
	created?: string;
	owner: OwnerIdentity;
}

export type Liveness = "live" | "dead" | "unknown";

/** Finds recorded processes still running. */
export interface StaleFinder {
	/** What to kill, and records still running. Null when no scan can run. */
	find(saved: readonly SavedProcess[]): Promise<{ kill: number[]; keep: SavedProcess[] } | null>;
	/** A new process's identity; null when unknown. */
	stamp?(pid: number): Promise<string | null>;
	kill(pid: number): void;
}

////////////////////////////////
//  Constants

const STAMP_QUERY_MS = 20_000;

/** Fields after the name in `/proc/<pid>/stat`, up to `starttime`. */
const START_FIELD = 19;

////////////////////////////////
//  Functions & Helpers

function killOne(pid: number): void {
	try {
		process.kill(pid, "SIGKILL");
	} catch {
		// Already gone.
	}
}

const isDigits = (text: string): boolean => text !== "" && [...text].every((char) => char >= "0" && char <= "9");

/** Whitespace-separated fields. */
function fieldsOf(text: string): string[] {
	const fields: string[] = [];
	let field = "";
	for (const char of text) {
		if (isSpace(char.charCodeAt(0))) {
			if (field !== "") fields.push(field);
			field = "";
		} else field += char;
	}
	if (field !== "") fields.push(field);
	return fields;
}

/** Read failures a scan passes over. */
const PASSED = new Set<unknown>([
	// Ended during the scan.
	"ENOENT",
	"ESRCH",
	// Another user's: never one this user launched.
	"EACCES",
	"EPERM",
]);

/** Every readable process environment; null when `/proc` cannot be scanned. */
export async function procEnvirons(): Promise<Array<{ pid: number; environ: string }> | null> {
	const names = await readdir("/proc").catch(() => null);
	if (names === null) return null;
	const live: Array<{ pid: number; environ: string }> = [];
	for (const name of names) {
		if (!isDigits(name)) continue;
		try {
			const environ = new TextDecoder().decode(await readFile(`/proc/${name}/environ`));
			live.push({ pid: integerOfText(name) ?? 0, environ });
		} catch (error) {
			if (typeof error === "object" && error !== null && "code" in error && PASSED.has(error.code)) continue;
			return null;
		}
	}
	return live;
}

/** Windows creation stamps; missing pids are gone, a failed query null. */
function creationStamps(pids: readonly number[]): Promise<Map<number, string> | null> {
	if (pids.length === 0) return Promise.resolve(new Map());
	const filter = pids.map((pid) => `ProcessId=${numberText(pid)}`).join(" OR ");
	const script = `$ErrorActionPreference = 'Stop'; Get-CimInstance Win32_Process -Filter '${filter}' | ForEach-Object { "$($_.ProcessId) $($_.CreationDate.ToFileTimeUtc())" }`;
	return new Promise((resolve) => {
		execFile(
			"powershell.exe",
			["-NoProfile", "-NonInteractive", "-Command", script],
			{ windowsHide: true, timeout: STAMP_QUERY_MS },
			(error, stdout) => {
				if (error !== null) return resolve(null);
				const stamps = new Map<number, string>();
				for (const line of stdout.split("\n")) {
					const [pid, stamp, ...rest] = fieldsOf(line);
					if (pid === undefined || stamp === undefined || rest.length > 0 || !isDigits(stamp)) continue;
					const id = integerOfText(pid);
					if (id !== undefined) stamps.set(id, stamp);
				}
				resolve(stamps);
			},
		);
	});
}

////////////////////////////////
//  Functions

/** Stable process identity where the OS gives one. */
export async function processStartStamp(pid: number): Promise<string | null> {
	if (process.platform === "linux") {
		const stat = await readFile(`/proc/${numberText(pid)}/stat`, "utf8").catch(() => null);
		if (stat === null) return null;
		// The name may hold spaces and parentheses.
		const close = lastIndexOfText(stat, ")");
		if (close < 0) return null;
		return fieldsOf(sliceText(stat, close + 1))[START_FIELD] ?? null;
	}
	if (process.platform === "win32") return (await creationStamps([pid]))?.get(pid) ?? null;
	return null;
}

export async function ownerLiveness(owner: OwnerIdentity): Promise<Liveness> {
	const stamp = await processStartStamp(owner.pid);
	if (stamp !== null) return stamp === owner.created ? "live" : "dead";
	try {
		process.kill(owner.pid, 0);
		return "unknown";
	} catch (error) {
		const code = typeof error === "object" && error !== null && "code" in error ? error.code : undefined;
		return code === "ESRCH" ? "dead" : "unknown";
	}
}

/** Linux: a process carries its record's marker in its environment under `name`. */
export function markerFinder(
	name: string,
	environs: () => Promise<Array<{ pid: number; environ: string }> | null> = procEnvirons,
	kill: (pid: number) => void = killOne,
): StaleFinder {
	return {
		find: async (saved) => {
			if (saved.length === 0) return { kill: [], keep: [] };
			const wanted = new Set(saved.map((each) => `${name}=${each.marker}`));
			const live = await environs().catch(() => null);
			if (live === null) return null;
			const found = live.flatMap(({ pid, environ }) => {
				const entry = environ.split("\0").find((each) => wanted.has(each));
				return entry === undefined ? [] : [{ pid, marker: sliceText(entry, indexOfText(entry, "=") + 1) }];
			});
			const seen = new Set(found.map((each) => each.marker));
			return { kill: found.map((each) => each.pid), keep: saved.filter((each) => seen.has(each.marker)) };
		},
		kill,
	};
}

/** Windows: a record's pid with its stamp. A record without a stamp is kept while its pid lives. */
export function stampFinder(
	stamps: (pids: readonly number[]) => Promise<Map<number, string> | null> = creationStamps,
	kill: (pid: number) => void = (pid) => signalGroup(pid, "kill", true),
): StaleFinder {
	return {
		find: async (saved) => {
			const bound = saved.filter((each) => each.pid !== undefined);
			if (bound.length === 0) return { kill: [], keep: [] };
			const now = await stamps(bound.map((each) => each.pid ?? 0));
			if (now === null) return null;
			const matched = bound.filter(
				(each) => each.created !== undefined && now.get(each.pid ?? 0) === each.created,
			);
			const unstamped = bound.filter((each) => each.created === undefined && now.has(each.pid ?? 0));
			return { kill: matched.map((each) => each.pid ?? 0), keep: [...matched, ...unstamped] };
		},
		stamp: async (pid) => (await stamps([pid]))?.get(pid) ?? null,
		kill,
	};
}

/** None on macOS. */
export function platformFinder(markerName: string): StaleFinder | null {
	if (process.platform === "linux") return markerFinder(markerName);
	if (process.platform === "win32") return stampFinder();
	return null;
}
