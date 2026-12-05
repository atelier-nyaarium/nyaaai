// Caller paths in; real paths out.

import { shapeSet, z } from "../shape";

////////////////////////////////
//  Shapes

const filePath = z.string().min(1);

export const ReadFileInput = z.object({
	file: filePath,
	/** One-based line. */
	offset: z.int().min(1).exactOptional(),
	limit: z.int().min(1).exactOptional(),
});
export type ReadFileInput = z.infer<typeof ReadFileInput>;

/** Empty page: `to` = `from - 1`. */
export const PageLines = z.object({ from: z.int(), to: z.int(), of: z.int() });
export type PageLines = z.infer<typeof PageLines>;

export const ReadFileOutput = z.object({
	file: z.string(),
	/** Number, tab, line. */
	text: z.string(),
	lines: PageLines,
});
export type ReadFileOutput = z.infer<typeof ReadFileOutput>;

export const ListFolderInput = z.object({ folder: filePath });
export type ListFolderInput = z.infer<typeof ListFolderInput>;

export const ListedKind = z.enum(["file", "folder", "link"]);
export type ListedKind = z.infer<typeof ListedKind>;

export const ListedEntry = z.object({ name: z.string(), kind: ListedKind });
export type ListedEntry = z.infer<typeof ListedEntry>;

export const ListFolderOutput = z.object({
	folder: z.string(),
	entries: z.array(ListedEntry),
	truncated: z.literal(true).exactOptional(),
});
export type ListFolderOutput = z.infer<typeof ListFolderOutput>;

export const FindFilesInput = z.object({ pattern: z.string().min(1).max(256) });
export type FindFilesInput = z.infer<typeof FindFilesInput>;

export const FindFilesOutput = z.object({
	files: z.array(z.string()),
	truncated: z.literal(true).exactOptional(),
});
export type FindFilesOutput = z.infer<typeof FindFilesOutput>;

export const GrepMode = z.enum(["text", "regex"]);
export type GrepMode = z.infer<typeof GrepMode>;

export const GrepInput = z.object({
	pattern: z.string().min(1).max(2000),
	mode: GrepMode.exactOptional(),
	path: filePath.exactOptional(),
	limit: z.int().min(1).max(200).exactOptional(),
});
export type GrepInput = z.infer<typeof GrepInput>;

/** One-based; UTF-16 columns. */
export const GrepMatch = z.object({
	file: z.string(),
	line: z.int(),
	column: z.int(),
	text: z.string(),
});
export type GrepMatch = z.infer<typeof GrepMatch>;

export const GrepOutput = z.object({
	matches: z.array(GrepMatch),
	truncated: z.literal(true).exactOptional(),
	scanIncomplete: z.literal(true).exactOptional(),
});
export type GrepOutput = z.infer<typeof GrepOutput>;

export const WriteFileInput = z.object({ file: filePath, text: z.string() });
export type WriteFileInput = z.infer<typeof WriteFileInput>;

export const EditFileInput = z.object({
	file: filePath,
	oldText: z.string().min(1),
	newText: z.string(),
	replaceAll: z.boolean().exactOptional(),
});
export type EditFileInput = z.infer<typeof EditFileInput>;

export const CreateFileInput = z.object({ file: filePath, text: z.string() });
export type CreateFileInput = z.infer<typeof CreateFileInput>;

export const DeleteFileInput = z.object({ file: filePath });
export type DeleteFileInput = z.infer<typeof DeleteFileInput>;

/** Reports the real path. */
export const WrittenOutput = z.object({ file: z.string() });
export type WrittenOutput = z.infer<typeof WrittenOutput>;

export const filesSet = shapeSet("files", {
	ReadFileInput,
	PageLines,
	ReadFileOutput,
	ListFolderInput,
	ListedKind,
	ListedEntry,
	ListFolderOutput,
	FindFilesInput,
	FindFilesOutput,
	GrepMode,
	GrepInput,
	GrepMatch,
	GrepOutput,
	WriteFileInput,
	EditFileInput,
	CreateFileInput,
	DeleteFileInput,
	WrittenOutput,
});
