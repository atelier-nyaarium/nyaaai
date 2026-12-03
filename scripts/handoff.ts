// Opens a Claude Code session in another CLI.
// Run: bun scripts/handoff.ts <session id or file> [--to opencode|text] [--dir <folder>] [--model <provider/model>]

import { spawnSync } from "node:child_process";
import { closeSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { randomIds } from "@nyaaai/contract/id";
import { parseJson } from "@nyaaai/contract/json";
import { systemClock } from "@nyaaai/contract/time";
import { versionIn } from "@nyaaai/operator/claude/cliVersion";
import { handoffOfClaude } from "@nyaaai/operator/claude/handoff";
import { sessionLines } from "@nyaaai/operator/claude/sessionFile";
import { type Handoff, handoffText } from "@nyaaai/operator/handoff";
import { OPENCODE_SEED_VERSIONS, type OpenCodeModel, openCodeSeed } from "@nyaaai/operator/opencode/seed";

////////////////////////////////
//  Constants

const USAGE =
	"Run: bun scripts/handoff.ts <session id or file> [--to opencode|text] [--dir <folder>] [--model <provider/model>]";

////////////////////////////////
//  Functions & Helpers

const modified = (file: string): number | undefined => {
	const held = statSync(file, { throwIfNoEntry: false });
	return held?.isFile() ? held.mtimeMs : undefined;
};

/** A session continued elsewhere has two files; the newest wins. */
function sessionFile(named: string): string {
	if (modified(named) !== undefined) return path.resolve(named);
	const projects = path.join(process.env["CLAUDE_CONFIG_DIR"] ?? path.join(homedir(), ".claude"), "projects");
	const [found] = readdirSync(projects)
		.map((project) => path.join(projects, project, `${named}.jsonl`))
		.map((file) => ({ file, at: modified(file) ?? 0 }))
		.filter(({ at }) => at > 0)
		.sort((a, b) => b.at - a.at);
	if (!found) throw new Error(`No Claude Code session or file is named ${named}.`);
	return found.file;
}

/** The handoff and the folder the session began in. */
async function readSession(file: string): Promise<{ handoff: Handoff; began: string | undefined }> {
	let began: string | undefined;
	async function* lines() {
		for await (const line of sessionLines(file)) {
			if (began === undefined) {
				const folder = (parseJson(line) as { cwd?: unknown } | null | undefined)?.cwd;
				if (typeof folder === "string") began = folder;
			}
			yield line;
		}
	}
	const made = await handoffOfClaude(lines(), { path: file });
	if (!made.ok) throw new Error(made.detail);
	return { handoff: made.handoff, began };
}

const privateFolder = (): string => mkdtempSync(path.join(tmpdir(), "nyaaai-handoff-"));

function writePrivate(folder: string, name: string, text: string): string {
	const file = path.join(folder, name);
	writeFileSync(file, text, { mode: 0o600, flag: "wx" });
	return file;
}

function modelOf(text: string): OpenCodeModel {
	const at = text.indexOf("/");
	if (at < 1 || at === text.length - 1) throw new Error("--model takes <provider/model>.");
	return { providerID: text.slice(0, at), id: text.slice(at + 1) };
}

/** PATH precedes OpenCode's own folder. */
function installedOpenCode(): { bin: string; version: string } | undefined {
	for (const bin of ["opencode", path.join(homedir(), ".opencode", "bin", "opencode")]) {
		const ran = spawnSync(bin, ["--version"], { encoding: "utf8" });
		if (ran.status === 0) return { bin, version: versionIn(ran.stdout) ?? "of an unknown version" };
	}
	return undefined;
}

const quoted = (text: string): string => `'${text.replaceAll("'", "'\\''")}'`;

function importSeed(bin: string, seed: string, folder: string): void {
	const held = privateFolder();
	// The folder outlives no signal.
	for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => {});
	try {
		const file = writePrivate(held, "session.json", seed);
		// A service it starts would hold a pipe open.
		const said = path.join(held, "said.txt");
		const out = openSync(said, "wx", 0o600);
		const ran = spawnSync(bin, ["session", "import", "--directory", folder, file], {
			cwd: folder,
			stdio: ["ignore", out, out],
		});
		closeSync(out);
		if (ran.status !== 0)
			throw new Error(`OpenCode refused the session; --to text still works.\n${readFileSync(said, "utf8")}`);
	} finally {
		rmSync(held, { recursive: true, force: true });
	}
}

/** False when this OpenCode is not proven. */
function toOpenCode(handoff: Handoff, folder: string, model: OpenCodeModel | undefined): boolean {
	const found = installedOpenCode();
	if (!found) {
		console.log("OpenCode is not installed.");
		return false;
	}
	if (!OPENCODE_SEED_VERSIONS.includes(found.version)) {
		console.log(`OpenCode ${found.version} is not proven; ${OPENCODE_SEED_VERSIONS.join(", ")} is.`);
		return false;
	}
	if (!statSync(folder, { throwIfNoEntry: false })?.isDirectory())
		throw new Error(`There is no folder ${folder}; name one with --dir.`);
	const seed = openCodeSeed(handoff, { ids: randomIds, clock: systemClock, folder, ...(model ? { model } : {}) });
	importSeed(found.bin, seed, folder);
	const { id } = JSON.parse(seed).info;
	console.log(`OpenCode session: ${id}\nOpen it with: ${quoted(found.bin)} --session ${id} ${quoted(folder)}`);
	return true;
}

////////////////////////////////
//  Main

async function main(): Promise<void> {
	const { values, positionals } = parseArgs({
		allowPositionals: true,
		options: {
			to: { type: "string", default: "opencode" },
			dir: { type: "string" },
			model: { type: "string" },
		},
	});
	const [named, ...extra] = positionals;
	if (!named || extra.length > 0 || !["opencode", "text"].includes(values.to)) throw new Error(USAGE);
	const model = values.model === undefined ? undefined : modelOf(values.model);

	const { handoff, began } = await readSession(sessionFile(named));
	const folder = path.resolve(values.dir ?? began ?? ".");
	if (values.to === "opencode" && toOpenCode(handoff, folder, model)) return;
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
