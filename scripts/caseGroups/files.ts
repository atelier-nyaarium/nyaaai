import path from "node:path";
import { commit, type FileAct } from "@nyaaai/agentic/files/commit";
import { globMatcher, nameMatcher } from "@nyaaai/agentic/files/glob";
import { filesInputBytes, filesPack } from "@nyaaai/agentic/files/pack";
import { paged, shows } from "@nyaaai/agentic/files/page";
import { FILE_REFUSALS } from "@nyaaai/agentic/files/refusals";
import { SeenFiles } from "@nyaaai/agentic/files/seen";
import {
	ABSENT,
	decode,
	encode,
	type Image,
	imageOf,
	type LineEnding,
	lineEndingOf,
	linesOf,
	readable,
	visibleHash,
} from "@nyaaai/agentic/files/text";
import type { FileClass } from "@nyaaai/agentic/files/walk";
import { base64Decode, base64Encode } from "@nyaaai/contract/base64";
import { sha256Hex } from "@nyaaai/contract/sha256";
import { z } from "@nyaaai/contract/shape";
import { ToolDescriptor, ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import { diskFolder } from "@nyaaai/process/folder";
import { PathLocks } from "@nyaaai/process/locks";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { dumped, plant, TreeEntry } from "@nyaaai/testkit/tree";
import { fileCases } from "../caseSources/files";
import { mountedPack, packDescriptors } from "./toolHost";

////////////////////////////////
//  Shapes

const FilesEnding = z.enum(["lf", "crlf", "mixed", "none"]);

const FilesRefused = z.object({ kind: z.literal("refused"), code: z.string() });

const FilesRead = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("text"), text: z.string(), bom: z.boolean() }),
	FilesRefused,
]);

const FilesImage = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("absent") }),
	z.object({ kind: z.literal("image"), hash: z.string(), bom: z.boolean(), eol: FilesEnding }),
	FilesRefused,
]);

const FilesDecoded = z.object({
	read: FilesRead,
	image: FilesImage,
	lines: z.array(z.string()).exactOptional(),
	ending: FilesEnding.exactOptional(),
	visibleHash: z.string().exactOptional(),
});

const FilesMade = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("bytes"), base64: z.string(), hash: z.string() }),
	FilesRefused,
]);

const FilesPage = z.object({
	text: z.string(),
	lines: z.object({ from: z.int(), to: z.int(), of: z.int() }),
	shows: z.boolean(),
});

const FilesAct = z.object({
	kind: z.enum(["write", "create", "delete"]),
	/** Real root-relative path. */
	file: z.string(),
	text: z.string().exactOptional(),
});

/** Prior rule text; absent on create or missing. */
const FilesCommitted = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("ok"), saw: z.string().exactOptional() }),
	z.object({ kind: z.literal("refused"), code: z.string(), touched: z.literal(true).exactOptional() }),
]);

/** `unanswered`: no class. */
const FilesClass = z.enum(["plain", "redact", "omit", "unanswered"]);

/** Tree root by default. */
const FilesRoot = z.string().exactOptional();

const FilesCaps = z.object({
	fileBytes: z.int().min(1).exactOptional(),
	walkEntries: z.int().min(1).exactOptional(),
	foundFiles: z.int().min(1).exactOptional(),
	listedEntries: z.int().min(1).exactOptional(),
	grepBytes: z.int().min(1).exactOptional(),
	grepMs: z.int().min(1).exactOptional(),
});

/** Every refusal's slots. */
const FilesRefusalSlots = z.object({
	path: z.string(),
	count: z.int().min(0),
	bytes: z.int().min(0),
	limit: z.int().min(0),
	reason: z.string(),
	code: z.string(),
});

/** Plants before the call. */
const FilesCall = z.object({
	tool: z.string(),
	input: z.unknown(),
	room: z.int().min(0).exactOptional(),
	plant: z.array(TreeEntry).exactOptional(),
});

////////////////////////////////
//  Functions & Helpers

const ending = (eol: LineEnding | null | "mixed"): z.infer<typeof FilesEnding> =>
	eol === "mixed" ? "mixed" : eol === "\r\n" ? "crlf" : eol === "\n" ? "lf" : "none";

function bytesOf(text: string): Uint8Array {
	const bytes = base64Decode(text);
	if (bytes === undefined) throw new Error("not base64");
	return bytes;
}

const mountedAt = (root: string, under: string | undefined): string =>
	under === undefined ? root : path.join(root, under);

/** Each refusal of the pack, in `FILE_REFUSALS` order. */
function refusalsOf(slots: z.infer<typeof FilesRefusalSlots>): Record<keyof typeof FILE_REFUSALS, ToolFailure> {
	const { path: file, count, bytes, limit, reason, code } = slots;
	const made = FILE_REFUSALS;
	return {
		missing: made.missing(file),
		exists: made.exists(file),
		notFile: made.notFile(file),
		notFolder: made.notFolder(file),
		outsideRoot: made.outsideRoot(file),
		secretFile: made.secretFile(file),
		notRead: made.notRead(file),
		changedSinceRead: made.changedSinceRead(file),
		partialRead: made.partialRead(file),
		editNotFound: made.editNotFound(file),
		editNotUnique: made.editNotUnique(file, count),
		editNoChange: made.editNoChange(file),
		mixedEndings: made.mixedEndings(file),
		tooLarge: made.tooLarge(file, bytes, limit),
		textTooLarge: made.textTooLarge(file, bytes, limit),
		binary: made.binary(file),
		notUtf8: made.notUtf8(file),
		nullCharacter: made.nullCharacter(file),
		unpairedSurrogates: made.unpairedSurrogates(file),
		badPattern: made.badPattern(reason),
		ioFailed: made.ioFailed(file, code),
	};
}

/** Writes use the current image and report prior text. */
function actOf(act: z.infer<typeof FilesAct>, saw: (before: Image) => void): FileAct {
	const text = act.text ?? "";
	if (act.kind === "create") return { kind: "create", file: act.file, text };
	if (act.kind === "delete")
		return {
			kind: "delete",
			file: act.file,
			check: (before) => {
				saw(before);
				return before.exists ? undefined : FILE_REFUSALS.missing(act.file);
			},
		};
	return {
		kind: "write",
		file: act.file,
		compose: (before) => {
			saw(before);
			if (!before.exists) return { ok: false, error: FILE_REFUSALS.missing(act.file) };
			const made = imageOf(act.file, text, before);
			return made.ok ? { ...made, view: { hash: visibleHash(made.image.text), whole: true } } : made;
		},
	};
}

////////////////////////////////
//  Group

export const files = caseGroup("files", {
	shapes: {
		FilesEnding,
		FilesRefused,
		FilesRead,
		FilesImage,
		FilesDecoded,
		FilesMade,
		FilesPage,
		FilesAct,
		FilesCommitted,
		FilesClass,
		FilesCaps,
		FilesCall,
	},
	kinds: {
		/** Base64 byte inputs. */
		sha256: kind(z.object({ inputs: z.array(z.string()) }), z.object({ hashes: z.array(z.string()) }), (input) => ({
			hashes: input.inputs.map((held) => sha256Hex(bytesOf(held))),
		})),

		/** No base64: missing file. */
		decode: kind(
			z.object({
				files: z.array(
					z.object({ base64: z.string().exactOptional(), maxBytes: z.int().min(0).exactOptional() }),
				),
			}),
			z.object({ results: z.array(FilesDecoded) }),
			(input) => ({
				results: input.files.map((held): z.input<typeof FilesDecoded> => {
					const bytes = held.base64 === undefined ? null : bytesOf(held.base64);
					const decoded = decode("a.txt", bytes, held.maxBytes);
					const image: z.input<typeof FilesImage> = !decoded.ok
						? { kind: "refused", code: decoded.error.code }
						: decoded.image.exists
							? {
									kind: "image",
									hash: decoded.image.hash,
									bom: decoded.image.bom,
									eol: ending(decoded.image.eol),
								}
							: { kind: "absent" };
					if (bytes === null) return { read: { kind: "refused", code: "missing" }, image };
					const read = readable("a.txt", bytes, held.maxBytes);
					if (!read.ok) return { read: { kind: "refused", code: read.error.code }, image };
					return {
						read: { kind: "text", text: read.text, bom: read.bom },
						image,
						lines: linesOf(read.text),
						ending: ending(lineEndingOf(read.text)),
						visibleHash: visibleHash(read.text),
					};
				}),
			}),
		),

		/** `like` gives current bytes; omitted means absent. */
		image: kind(
			z.object({
				edits: z.array(
					z.object({
						text: z.string(),
						like: z.string().exactOptional(),
						maxBytes: z.int().min(0).exactOptional(),
					}),
				),
			}),
			z.object({ results: z.array(FilesMade) }),
			(input) => ({
				results: input.edits.map((edit): z.input<typeof FilesMade> => {
					const before = edit.like === undefined ? ABSENT : decode("a.txt", bytesOf(edit.like));
					if (!("exists" in before) && !before.ok) return { kind: "refused", code: before.error.code };
					const like = "exists" in before ? before : before.image;
					const made = imageOf("a.txt", edit.text, like, edit.maxBytes);
					if (!made.ok) return { kind: "refused", code: made.error.code };
					return { kind: "bytes", base64: base64Encode(encode(made.image)), hash: made.image.hash };
				}),
			}),
		),

		/** `name` uses name matching; otherwise a whole-path glob. */
		glob: kind(
			z.object({
				checks: z.array(
					z.object({ pattern: z.string(), path: z.string(), name: z.literal(true).exactOptional() }),
				),
			}),
			z.object({ results: z.array(z.boolean()) }),
			(input) => ({
				results: input.checks.map((check) =>
					(check.name ? nameMatcher(check.pattern) : globMatcher(check.pattern))(check.path),
				),
			}),
		),

		page: kind(
			z.object({
				text: z.string(),
				pages: z.array(
					z.object({ offset: z.int().min(1).exactOptional(), limit: z.int().min(1).exactOptional() }),
				),
			}),
			z.object({ pages: z.array(FilesPage) }),
			(input) => ({
				pages: input.pages.map(({ offset, limit }) => {
					const page = paged(input.text, offset, limit);
					return { ...page, shows: shows(page) };
				}),
			}),
		),

		/** `together` starts calls concurrently. */
		commit: kind(
			z.object({
				tree: z.array(TreeEntry),
				root: FilesRoot,
				acts: z.array(FilesAct),
				together: z.literal(true).exactOptional(),
			}),
			z.object({ results: z.array(FilesCommitted), tree: z.array(TreeEntry) }),
			async (input, context) => {
				const root = context.tmp();
				plant(root, input.tree);
				const ports = { folder: await diskFolder(mountedAt(root, input.root)), locks: new PathLocks() };
				const run = async (act: z.infer<typeof FilesAct>): Promise<z.input<typeof FilesCommitted>> => {
					let saw: string | undefined;
					const landed = await commit(
						ports,
						actOf(act, (before) => {
							if (before.exists) saw = before.text;
						}),
					);
					if (!landed.ok) {
						const touched = landed.touched === true ? { touched: true as const } : {};
						return { kind: "refused", code: landed.error.code, ...touched };
					}
					return { kind: "ok", ...(saw === undefined ? {} : { saw }) };
				};
				const results: z.input<typeof FilesCommitted>[] = [];
				if (input.together) results.push(...(await Promise.all(input.acts.map(run))));
				else for (const act of input.acts) results.push(await run(act));
				return { results, tree: dumped(root) };
			},
			{ context: true },
		),

		/** Ordered calls update ledger. */
		pack: kind(
			z.object({
				tree: z.array(TreeEntry),
				root: FilesRoot,
				/** Missing entries are plain. */
				classes: z.record(z.string(), FilesClass).exactOptional(),
				ignored: z.array(z.string()).exactOptional(),
				caps: FilesCaps.exactOptional(),
				calls: z.array(FilesCall),
			}),
			z.object({ answers: z.array(ToolOutcome), tree: z.array(TreeEntry) }),
			async (input, context) => {
				const root = context.tmp();
				const seen = new SeenFiles();
				const { classes, ignored } = input;
				const classify =
					classes === undefined
						? {}
						: {
								classify: async (paths: readonly string[]) => {
									const answers = new Map<string, FileClass>();
									for (const at of paths) {
										const held = classes[at] ?? "plain";
										if (held !== "unanswered") answers.set(at, held);
									}
									return answers;
								},
							};
				const ignoring =
					ignored === undefined
						? {}
						: {
								ignored: async (paths: readonly string[]) =>
									new Set(paths.filter((at) => ignored.includes(at))),
							};
				return mountedPack({
					folder: root,
					tree: input.tree,
					source: "files",
					tools: async () =>
						filesPack({
							folder: await diskFolder(mountedAt(root, input.root)),
							seen: () => seen,
							...classify,
							...ignoring,
							...(input.caps === undefined ? {} : { caps: input.caps }),
						}),
					settled: (outcome) => seen.record(outcome.effect, outcome.status === "ok"),
					maxInputBytes: filesInputBytes(input.caps?.fileBytes),
					calls: input.calls,
				});
			},
			{ context: true },
		),

		descriptors: kind(z.object({}), z.object({ descriptors: z.array(ToolDescriptor) }), async () => {
			const folder = await diskFolder(".");
			return { descriptors: packDescriptors("files", filesPack({ folder, seen: () => new SeenFiles() })) };
		}),

		/** Every refusal, from the same slots. */
		refusals: kind(
			FilesRefusalSlots,
			z.object({ refusals: z.array(z.object({ name: z.string(), failure: ToolFailure })) }),
			(input) => ({
				refusals: Object.entries(refusalsOf(input)).map(([name, failure]) => ({ name, failure })),
			}),
		),
	},
	sources: casesFor("files", fileCases),
});
