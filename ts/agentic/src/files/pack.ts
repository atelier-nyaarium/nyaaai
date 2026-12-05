import { numberText } from "@nyaaai/contract/number";
import { compareText } from "@nyaaai/contract/order";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { AnyShape } from "@nyaaai/contract/shape";
import {
	CreateFileInput,
	DeleteFileInput,
	EditFileInput,
	FindFilesInput,
	FindFilesOutput,
	GrepInput,
	GrepOutput,
	type ListedEntry,
	ListFolderInput,
	ListFolderOutput,
	ReadFileInput,
	ReadFileOutput,
	WriteFileInput,
	WrittenOutput,
} from "@nyaaai/contract/shapes/files";
import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { strictSchemaOf } from "@nyaaai/contract/strictSchema";
import { textLength } from "@nyaaai/contract/text";
import type { Scheduler } from "@nyaaai/contract/time";
import type { Folder } from "@nyaaai/process/folder";
import { PathLocks } from "@nyaaai/process/locks";
import type { Unresolved } from "@nyaaai/process/paths";
import {
	filePageCut,
	filesCreateFile,
	filesDeleteFile,
	filesEditFile,
	filesFindFiles,
	filesGrep,
	filesListFolder,
	filesReadFile,
	filesWriteFile,
} from "../prompts";
import { rendered } from "../tools/render";
import type { Declared, Invocation, Ran, Tool } from "../tools/tool";
import { type Committed, commit, type FileAct, faultRefusal } from "./commit";
import { grep, lineFinder } from "./grep";
import { fittedPage, type Page, paged, READ_LINES, shows } from "./page";
import { FILE_REFUSALS } from "./refusals";
import { exactEdit, removal, wholeWrite } from "./rules";
import type { SeenRead } from "./seen";
import { MAX_FILE_BYTES, readable, visibleHash } from "./text";
import { classesOf, type FileClass, find, namesGit, walk } from "./walk";

////////////////////////////////
//  Interfaces & Types

/** Missing caps use defaults. */
export interface FilesCaps {
	/** Oversized reads fail; grep skips. */
	fileBytes?: number;
	walkEntries?: number;
	foundFiles?: number;
	listedEntries?: number;
	grepBytes?: number;
	grepMs?: number;
}

/** `C` is host context. */
export interface FilesPorts<C> {
	folder: Folder;
	/** Defaults to new `PathLocks`. */
	locks?: Pick<PathLocks, "hold">;
	/** Files visible this call. */
	seen(context: C): SeenRead;
	/** Optional effect ledger scope. */
	scope?(context: C): string | undefined;
	/** Paths a walk skips. */
	ignored?(paths: readonly string[]): Promise<ReadonlySet<string>>;
	/** Reclassifies each call; missing answers redact; no classifier means plain. */
	classify?(files: readonly string[]): Promise<ReadonlyMap<string, FileClass>>;
	caps?: FilesCaps;
	scheduler?: Pick<Scheduler, "nowMs" | "sleep">;
}

type Resolved = { ok: true; path: string } | { ok: false; error: ToolFailure };

////////////////////////////////
//  Constants

export const LIST_ENTRIES = 1000;

/** Per-call input overhead. */
const INPUT_OVERHEAD = 64 * 1024;

const FIELD_TEXTS = {
	file: "File path.",
	folder: "Folder path.",
	offset: "First line, from 1.",
	limit: `Line count. Default ${numberText(READ_LINES)}.`,
	pattern: "Name or glob.",
	oldText: "Exact text to replace.",
	replaceAll: "Replace every match.",
} as const;

const GREP_TEXTS = {
	pattern: 'Case-sensitive substring, or a `/pattern/flags` regex with `mode: "regex"`.',
	mode: "How `pattern` reads. Default `text`.",
	path: "File or folder path, such as src/tools or src/tools/tool.ts.",
	limit: "Matches shown. Default 50.",
} as const;

const READER = { readOnly: true, concurrent: true } as const;

export const FILES_DESCRIPTORS = {
	read_file: declared("read_file", filesReadFile, ReadFileInput, ReadFileOutput, FIELD_TEXTS, {
		...READER,
		restores: true,
	}),
	list_folder: declared("list_folder", filesListFolder, ListFolderInput, ListFolderOutput, FIELD_TEXTS, {
		...READER,
		restores: true,
	}),
	find_files: declared("find_files", filesFindFiles, FindFilesInput, FindFilesOutput, FIELD_TEXTS, READER),
	grep: declared("grep", filesGrep, GrepInput, GrepOutput, GREP_TEXTS, READER),
	write_file: declared("write_file", filesWriteFile, WriteFileInput, WrittenOutput, FIELD_TEXTS, {}),
	edit_file: declared("edit_file", filesEditFile, EditFileInput, WrittenOutput, FIELD_TEXTS, {}),
	create_file: declared("create_file", filesCreateFile, CreateFileInput, WrittenOutput, FIELD_TEXTS, {}),
	delete_file: declared("delete_file", filesDeleteFile, DeleteFileInput, WrittenOutput, FIELD_TEXTS, {}),
} as const;

////////////////////////////////
//  Functions & Helpers

function described(schema: Json, texts: Readonly<Record<string, string>>): Json {
	if (typeof schema !== "object" || schema === null || Array.isArray(schema)) return schema;
	const properties = schema["properties"];
	if (typeof properties !== "object" || properties === null || Array.isArray(properties)) return schema;
	const held: Record<string, Json> = {};
	for (const [name, property] of Object.entries(properties)) {
		const text = texts[name];
		const isObject = typeof property === "object" && property !== null && !Array.isArray(property);
		held[name] = text !== undefined && isObject ? { ...property, description: text } : property;
	}
	return { ...schema, properties: held };
}

function declared(
	name: string,
	description: string,
	input: AnyShape,
	output: AnyShape,
	texts: Readonly<Record<string, string>>,
	traits: { readOnly?: true; concurrent?: true; restores?: true },
): Declared {
	return {
		name,
		description,
		inputSchema: described(strictSchemaOf(input), texts) as Record<string, Json>,
		...(traits.concurrent === undefined ? {} : { concurrent: true }),
		...(traits.restores === undefined ? {} : { restores: true }),
		outputSchema: strictSchemaOf(output, "output") as Record<string, Json>,
		...(traits.readOnly === undefined ? {} : { readOnly: true }),
	};
}

/** File cap plus overhead. */
export const filesInputBytes = (fileBytes: number = MAX_FILE_BYTES): number => fileBytes + INPUT_OVERHEAD;

/** Maps failures to refusals. */
function unresolved(raw: string, why: Unresolved): ToolFailure {
	switch (why) {
		case "noRoot":
			return FILE_REFUSALS.missing(raw);
		case "unreadable":
			return FILE_REFUSALS.ioFailed(raw, why);
		default:
			return FILE_REFUSALS.outsideRoot(raw);
	}
}

const scoped = (scope: string | undefined): { scope?: string } => (scope === undefined ? {} : { scope });

/** Partial writes hide views. */
function landed(file: string, committed: Committed, scope: string | undefined): Ran {
	const written = (views: { views?: { file: string; hash: string; whole: boolean }[] }): CallEffect => ({
		kind: "written",
		files: [file],
		...views,
		...scoped(scope),
	});
	if (committed.ok) {
		const views = committed.view === undefined ? {} : { views: [{ file, ...committed.view }] };
		return { ok: true, value: { file }, effect: written(views) };
	}
	return committed.touched === true
		? { ok: false, error: committed.error, effect: written({}) }
		: { ok: false, error: committed.error };
}

export function filesPack<C>(ports: FilesPorts<C>): Tool<C>[] {
	const { folder } = ports;
	const caps = ports.caps ?? {};
	const fileBytes = caps.fileBytes ?? MAX_FILE_BYTES;
	const locks = ports.locks ?? new PathLocks();
	const commitPorts = { folder, locks, maxBytes: fileBytes };
	const walkPorts = {
		folder,
		...(ports.ignored === undefined ? {} : { ignored: ports.ignored }),
		...(ports.classify === undefined ? {} : { classify: ports.classify }),
		...(caps.walkEntries === undefined ? {} : { maxEntries: caps.walkEntries }),
	};

	const resolved = async (raw: string): Promise<Resolved> => {
		const held = await folder.resolve(raw);
		return held.ok ? held : { ok: false, error: unresolved(raw, held.why) };
	};
	/** Refuse before file access; names `raw`, not a link's target. */
	const sealed = async (real: string, raw: string): Promise<ToolFailure | undefined> =>
		(await classesOf(ports, [real]))(real) === "plain" ? undefined : FILE_REFUSALS.secretFile(raw);
	const opened = async (raw: string): Promise<Resolved> => {
		const real = await resolved(raw);
		if (!real.ok) return real;
		const refused = await sealed(real.path, raw);
		return refused === undefined ? real : { ok: false, error: refused };
	};
	const tool = (descriptor: Declared, run: Tool<C>["run"]): Tool<C> => ({ descriptor, run });
	const written = async (
		raw: string,
		call: Invocation<C>,
		act: (file: string, seen: SeenRead, scope?: string) => FileAct,
	) => {
		const real = await opened(raw);
		if (!real.ok) return real;
		const scope = ports.scope?.(call.context);
		const done = await commit(commitPorts, act(real.path, ports.seen(call.context), scope), call.signal);
		return landed(real.path, done, scope);
	};

	return [
		tool(FILES_DESCRIPTORS.read_file, async (input, call): Promise<Ran> => {
			const { file, offset = 1, limit = READ_LINES } = input as ReadFileInput;
			const real = await opened(file);
			if (!real.ok) return real;
			const read = await folder.read(real.path, fileBytes);
			if (!read.ok) return { ok: false, error: faultRefusal(real.path, read, fileBytes) };
			const text = readable(real.path, read.bytes, fileBytes);
			if (!text.ok) return text;
			const pageValue = (page: Page): Json => ({ file: real.path, text: page.text, lines: { ...page.lines } });
			const noteOf = (page: Page): { note?: string } => {
				const { to, of } = page.lines;
				if (to >= Math.min(offset - 1 + limit, of)) return {};
				return { note: filePageCut({ to: numberText(to), of: numberText(of), next: numberText(to + 1) }) };
			};
			const { room } = call;
			const fits = (page: Page) =>
				room === undefined ||
				textLength(rendered({ status: "ok", value: pageValue(page), ...noteOf(page) }).text) <= room;
			// Each line costs a character.
			const page =
				room === undefined
					? paged(text.text, offset, limit)
					: fittedPage(text.text, offset, Math.min(limit, Math.max(1, room)), fits);
			const { from, to, of } = page.lines;
			const answer = { ok: true as const, value: pageValue(page), ...noteOf(page) };
			if (!shows(page)) return answer;
			const effect: CallEffect = {
				kind: "read",
				file: real.path,
				from,
				to,
				whole: of === 0 || (from === 1 && to === of),
				...(to === of && of > 0 ? { end: true as const } : {}),
				hash: visibleHash(text.text),
				...scoped(ports.scope?.(call.context)),
			};
			return { ...answer, effect };
		}),

		tool(FILES_DESCRIPTORS.list_folder, async (input, call): Promise<Ran> => {
			const { folder: raw } = input as ListFolderInput;
			const real = await resolved(raw);
			if (!real.ok) return real;
			const listed = await folder.list(real.path, caps.listedEntries ?? LIST_ENTRIES);
			if (!listed.ok) {
				const refused = await sealed(real.path, raw);
				return { ok: false, error: refused ?? faultRefusal(real.path, listed, fileBytes) };
			}
			const at = (name: string) => (real.path === "." ? name : `${real.path}/${name}`);
			const files = listed.entries.filter((entry) => entry.kind === "file").map((entry) => at(entry.name));
			const classOf = await classesOf(ports, files);
			const entries: ListedEntry[] = [];
			for (const { name, kind } of listed.entries) {
				if (kind === "other" || (kind === "file" && classOf(at(name)) === "omit")) continue;
				entries.push({ name, kind });
			}
			entries.sort((left, right) => compareText(left.name, right.name));
			const scope = ports.scope?.(call.context);
			return {
				ok: true,
				value: { folder: real.path, entries, ...(listed.more ? { truncated: true } : {}) },
				effect: { kind: "resource", key: `folder:${scope ?? ""}:${real.path}` },
			};
		}),

		tool(FILES_DESCRIPTORS.find_files, async (input, call): Promise<Ran> => {
			const { pattern } = input as FindFilesInput;
			const findPorts = { ...walkPorts, ...(caps.foundFiles === undefined ? {} : { maxFiles: caps.foundFiles }) };
			const found = await find(findPorts, pattern, ".", call.signal);
			return { ok: true, value: { ...found } };
		}),

		tool(FILES_DESCRIPTORS.grep, async (input, call): Promise<Ran> => {
			const { pattern, mode = "text", path, limit } = input as GrepInput;
			const finder = lineFinder(pattern, mode);
			if (!finder.ok) return finder;
			let under = ".";
			let files: string[] | undefined;
			if (path !== undefined) {
				const real = await resolved(path);
				if (!real.ok) return real;
				// Classify before fault details.
				const probe = await folder.list(real.path, 0);
				if (probe.ok) under = real.path;
				else {
					const refused = await sealed(real.path, path);
					if (refused !== undefined) return { ok: false, error: refused };
					if (probe.why !== "notFolder")
						return { ok: false, error: faultRefusal(real.path, probe, fileBytes) };
					files = [real.path];
				}
			}
			let complete = true;
			if (files === undefined) {
				const walked: string[] = [];
				const options = { intoGit: namesGit(under), signal: call.signal };
				complete = await walk(walkPorts, under, options, ({ file, sealed: isSealed }) => {
					if (!isSealed) walked.push(file);
					return true;
				});
				files = walked;
			}
			const grepPorts = {
				folder,
				maxBytes: fileBytes,
				...(caps.grepBytes === undefined ? {} : { maxReadBytes: caps.grepBytes }),
				...(caps.grepMs === undefined ? {} : { maxMs: caps.grepMs }),
				...(ports.scheduler === undefined ? {} : { scheduler: ports.scheduler }),
			};
			const scan = { files, complete, finder, ...(limit === undefined ? {} : { limit }) };
			return { ok: true, value: { ...(await grep(grepPorts, scan, call.signal)) } };
		}),

		tool(FILES_DESCRIPTORS.write_file, async (input, call) => {
			const { file, text } = input as WriteFileInput;
			return written(file, call, (real, seen, scope) => ({
				kind: "write",
				file: real,
				compose: (before) => wholeWrite({ file: real, text }, before, seen, fileBytes, scope),
			}));
		}),

		tool(FILES_DESCRIPTORS.edit_file, async (input, call) => {
			const { file, oldText, newText, replaceAll } = input as EditFileInput;
			const ask = (real: string) => ({ file: real, oldText, newText, ...(replaceAll ? { replaceAll } : {}) });
			return written(file, call, (real, seen, scope) => ({
				kind: "write",
				file: real,
				compose: (before) => exactEdit(ask(real), before, seen, fileBytes, scope),
			}));
		}),

		tool(FILES_DESCRIPTORS.create_file, async (input, call) => {
			const { file, text } = input as CreateFileInput;
			return written(file, call, (real) => ({ kind: "create", file: real, text }));
		}),

		tool(FILES_DESCRIPTORS.delete_file, async (input, call) => {
			const { file } = input as DeleteFileInput;
			return written(file, call, (real, seen, scope) => ({
				kind: "delete",
				file: real,
				check: (before) => removal(real, before, seen, scope),
			}));
		}),
	];
}
