// Opens a session of one CLI in another.
// Run: bun scripts/handoff.ts <session id or file> [--from claude|opencode|copilot] [--to claude|opencode|copilot|text]
//      [--dir <folder>] [--model <model>]

import { spawnSync } from "node:child_process";
import {
	closeSync,
	mkdirSync,
	mkdtempSync,
	openSync,
	readdirSync,
	readFileSync,
	realpathSync,
	rmSync,
	statSync,
	writeFileSync,
} from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { randomIds } from "@nyaaai/contract/id";
import { parseJson } from "@nyaaai/contract/json";
import type { HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { systemClock } from "@nyaaai/contract/time";
import { versionIn } from "@nyaaai/operator/claude/cliVersion";
import { handoffOfClaude } from "@nyaaai/operator/claude/handoff";
import { CLAUDE_SEED_VERSIONS, claudeSeed, claudeSessionPlace } from "@nyaaai/operator/claude/seed";
import { sessionLines } from "@nyaaai/operator/claude/sessionFile";
import { handoffOfCopilot } from "@nyaaai/operator/copilot/handoff";
import { COPILOT_SEED_VERSIONS, copilotSeed } from "@nyaaai/operator/copilot/seed";
import { type Handoff, handoffText } from "@nyaaai/operator/handoff";
import { handoffOfOpenCode } from "@nyaaai/operator/opencode/handoff";
import { OPENCODE_SEED_VERSIONS, type OpenCodeModel, openCodeSeed } from "@nyaaai/operator/opencode/seed";

////////////////////////////////
//  Interfaces & Types

interface Read {
	made: HandoffMade | HandoffRefused;
	/** Where the session ran. */
	folder: string | undefined;
}

interface Target {
	bin: string;
	folder: string;
	model: string | undefined;
}

interface Writer {
	name: string;
	command: string;
	versions: readonly string[];
	/** The command that opens the new session; absent when it has no place. */
	write(handoff: Handoff, target: Target): string | undefined;
}

////////////////////////////////
//  Constants

const USAGE =
	"Run: bun scripts/handoff.ts <session id or file> [--from claude|opencode|copilot] [--to claude|opencode|copilot|text] [--dir <folder>] [--model <model>]";

const CLAUDE_PROJECTS = path.join(process.env["CLAUDE_CONFIG_DIR"] ?? path.join(homedir(), ".claude"), "projects");
const COPILOT_SESSIONS = path.join(process.env["COPILOT_HOME"] ?? path.join(homedir(), ".copilot"), "session-state");

const PORTS = { ids: randomIds, clock: systemClock };

const SIGNALS = ["SIGINT", "SIGTERM", "SIGHUP"];

////////////////////////////////
//  Functions & Helpers

const modified = (file: string): number | undefined => {
	const held = statSync(file, { throwIfNoEntry: false });
	return held?.isFile() ? held.mtimeMs : undefined;
};

const quoted = (text: string): string => `'${text.replaceAll("'", "'\\''")}'`;

const privateFolder = (): string => mkdtempSync(path.join(tmpdir(), "nyaaai-handoff-"));

function writePrivate(folder: string, name: string, text: string): string {
	const file = path.join(folder, name);
	writeFileSync(file, text, { mode: 0o600, flag: "wx" });
	return file;
}

/** PATH precedes OpenCode's own folder. */
function installed(command: string): { bin: string; version: string } | undefined {
	const own = command === "opencode" ? [path.join(homedir(), ".opencode", "bin", command)] : [];
	for (const bin of [command, ...own]) {
		const ran = spawnSync(bin, ["--version"], { encoding: "utf8" });
		if (ran.status === 0) return { bin, version: versionIn(ran.stdout) ?? "of an unknown version" };
	}
	return undefined;
}

/** Runs with a private file to read; answers what it printed. */
function ran(bin: string, args: (held: string) => string[], cwd?: string): string {
	const held = privateFolder();
	// The folder outlives no signal.
	const ignore = () => {};
	for (const signal of SIGNALS) process.on(signal, ignore);
	try {
		// A service it starts would hold a pipe open.
		const [said, failed] = [path.join(held, "said.txt"), path.join(held, "failed.txt")];
		const [out, err] = [openSync(said, "wx", 0o600), openSync(failed, "wx", 0o600)];
		const { status } = spawnSync(bin, args(held), { ...(cwd ? { cwd } : {}), stdio: ["ignore", out, err] });
		closeSync(out);
		closeSync(err);
		const printed = readFileSync(said, "utf8");
		if (status !== 0) throw new Error(`${bin} refused the session.\n${printed}${readFileSync(failed, "utf8")}`);
		return printed;
	} finally {
		rmSync(held, { recursive: true, force: true });
		for (const signal of SIGNALS) process.off(signal, ignore);
	}
}

////////////////////////////////
//  Readers

/** A session continued elsewhere has two files; the newest wins. */
function claudeFile(id: string): string {
	const [found] = readdirSync(CLAUDE_PROJECTS)
		.map((project) => path.join(CLAUDE_PROJECTS, project, `${id}.jsonl`))
		.map((file) => ({ file, at: modified(file) ?? 0 }))
		.filter(({ at }) => at > 0)
		.sort((a, b) => b.at - a.at);
	if (!found) throw new Error(`No Claude Code session or file is named ${id}.`);
	return found.file;
}

function copilotFile(id: string): string {
	const file = path.join(COPILOT_SESSIONS, id, "events.jsonl");
	if (modified(file) === undefined) throw new Error(`No Copilot session or file is named ${id}.`);
	return file;
}

async function* watched(file: string, see: (row: unknown) => void): AsyncGenerator<string> {
	for await (const line of sessionLines(file)) {
		see(parseJson(line));
		yield line;
	}
}

async function readClaude(file: string): Promise<Read> {
	let began: string | undefined;
	const see = (row: unknown) => {
		const folder = (row as { cwd?: unknown } | null | undefined)?.cwd;
		if (began === undefined && typeof folder === "string") began = folder;
	};
	return { made: await handoffOfClaude(watched(file, see), { path: file }), folder: began };
}

async function readCopilot(file: string): Promise<Read> {
	let newest: string | undefined;
	const see = (row: unknown) => {
		const folder = (row as { data?: { context?: { cwd?: unknown } } } | null | undefined)?.data?.context?.cwd;
		if (typeof folder === "string") newest = folder;
	};
	return { made: await handoffOfCopilot(watched(file, see), { path: file }), folder: newest };
}

function readOpenCode(named: string, file: string | undefined): Read {
	const bin = file === undefined ? installed("opencode")?.bin : undefined;
	if (file === undefined && bin === undefined) throw new Error("OpenCode is not installed.");
	const text = bin === undefined ? readFileSync(named, "utf8") : ran(bin, () => ["session", "export", named]);
	const exported = parseJson(text) as { info?: { location?: { directory?: unknown } } } | undefined;
	const folder = exported?.info?.location?.directory;
	return {
		made: handoffOfOpenCode(text, { path: file ?? `opencode session export ${named}` }),
		folder: typeof folder === "string" ? folder : undefined,
	};
}

const READERS: Record<string, (named: string, file: string | undefined) => Read | Promise<Read>> = {
	claude: (named, file) => readClaude(file ?? claudeFile(named)),
	opencode: readOpenCode,
	copilot: (named, file) => readCopilot(file ?? copilotFile(named)),
};

////////////////////////////////
//  Writers

function modelOf(text: string): OpenCodeModel {
	const at = text.indexOf("/");
	if (at < 1 || at === text.length - 1) throw new Error("--model takes <provider/model> for OpenCode.");
	return { providerID: text.slice(0, at), id: text.slice(at + 1) };
}

/** Both find a session from its folder. */
const resumed = ({ bin, folder, model }: Target, id: string): string =>
	`cd ${quoted(folder)} && ${quoted(bin)} --resume ${id}${model === undefined ? "" : ` --model ${quoted(model)}`}`;

const WRITERS: Record<string, Writer> = {
	claude: {
		name: "Claude Code",
		command: "claude",
		versions: CLAUDE_SEED_VERSIONS,
		write(handoff, target) {
			const folder = realpathSync(target.folder);
			const { sessionId, text } = claudeSeed(handoff, { ...PORTS, folder });
			const place = claudeSessionPlace(folder, sessionId);
			if (place === undefined) return undefined;
			const file = path.join(CLAUDE_PROJECTS, place);
			mkdirSync(path.dirname(file), { recursive: true, mode: 0o700 });
			writePrivate(path.dirname(file), path.basename(file), text);
			return resumed(target, sessionId);
		},
	},
	opencode: {
		name: "OpenCode",
		command: "opencode",
		versions: OPENCODE_SEED_VERSIONS,
		write(handoff, { bin, folder, model }) {
			const chosen = model === undefined ? {} : { model: modelOf(model) };
			const seed = openCodeSeed(handoff, { ...PORTS, folder, ...chosen });
			const file = (held: string) => writePrivate(held, "session.json", seed);
			ran(bin, (held) => ["session", "import", "--directory", folder, file(held)], folder);
			return `${quoted(bin)} --session ${JSON.parse(seed).info.id} ${quoted(folder)}`;
		},
	},
	copilot: {
		name: "GitHub Copilot CLI",
		command: "copilot",
		versions: COPILOT_SEED_VERSIONS,
		write(handoff, target) {
			const file = (held: string) => writePrivate(held, "session.jsonl", copilotSeed(handoff, PORTS));
			const args = ["sessions", "import", "--output", "json", "--working-directory", target.folder];
			const printed = ran(target.bin, (held) => [...args, file(held)], target.folder);
			const { sessionId } = JSON.parse(printed);
			if (typeof sessionId !== "string") throw new Error(`Copilot named no session.\n${printed}`);
			return resumed(target, sessionId);
		},
	},
};

/** False when the CLI cannot take it. */
function opened(writer: Writer, handoff: Handoff, folder: string, model: string | undefined): boolean {
	const found = installed(writer.command);
	if (!found) {
		console.log(`${writer.name} is not installed.`);
		return false;
	}
	if (!writer.versions.includes(found.version)) {
		console.log(`${writer.name} ${found.version} is not proven; ${writer.versions.join(", ")} is.`);
		return false;
	}
	if (!statSync(folder, { throwIfNoEntry: false })?.isDirectory())
		throw new Error(`There is no folder ${folder}; name one with --dir.`);
	const command = writer.write(handoff, { bin: found.bin, folder, model });
	const placed = command !== undefined;
	console.log(placed ? `Open it with: ${command}` : `${writer.name} has no known place for ${folder}.`);
	return placed;
}

////////////////////////////////
//  Main

async function main(): Promise<void> {
	const { values, positionals } = parseArgs({
		allowPositionals: true,
		options: {
			from: { type: "string", default: "claude" },
			to: { type: "string", default: "opencode" },
			dir: { type: "string" },
			model: { type: "string" },
		},
	});
	const [named, ...extra] = positionals;
	const reader = READERS[values.from];
	const writer = WRITERS[values.to];
	if (!named || extra.length > 0 || !reader || (!writer && values.to !== "text")) throw new Error(USAGE);
	if (values.to === "opencode" && values.model !== undefined) modelOf(values.model);

	const read = await reader(named, modified(named) === undefined ? undefined : path.resolve(named));
	if (!read.made.ok) throw new Error(read.made.detail);
	const { handoff } = read.made;
	const folder = path.resolve(values.dir ?? read.folder ?? ".");
	if (writer && opened(writer, handoff, folder, values.model)) return;
	console.log(`Text: ${writePrivate(privateFolder(), "handoff.md", handoffText(handoff))}`);
}

if (import.meta.main) {
	try {
		await main();
	} catch (error) {
		console.error(error instanceof Error ? error.message : error);
		process.exitCode = 1;
	}
}
