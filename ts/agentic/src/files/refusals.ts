// Prompt-backed file refusals.

import { numberText } from "@nyaaai/contract/number";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import {
	fileBadPattern,
	fileBadPatternFix,
	fileBinary,
	fileBinaryFix,
	fileChangedSinceRead,
	fileChangedSinceReadFix,
	fileEditNoChange,
	fileEditNoChangeFix,
	fileEditNotFound,
	fileEditNotFoundFix,
	fileEditNotUnique,
	fileEditNotUniqueFix,
	fileExists,
	fileExistsFix,
	fileIoFailed,
	fileIoFailedFix,
	fileMissing,
	fileMissingFix,
	fileMixedEndings,
	fileMixedEndingsFix,
	fileNotFile,
	fileNotFileFix,
	fileNotFolder,
	fileNotFolderFix,
	fileNotRead,
	fileNotReadFix,
	fileNotUtf8,
	fileNotUtf8Fix,
	fileNullCharacter,
	fileNullCharacterFix,
	fileOutsideRoot,
	fileOutsideRootFix,
	filePartialRead,
	filePartialReadFix,
	fileSecret,
	fileSecretFix,
	fileTextTooLarge,
	fileTooLarge,
	fileTooLargeFix,
	fileUnpairedSurrogates,
	fileUnpairedSurrogatesFix,
} from "../prompts";

////////////////////////////////
//  Functions & Helpers

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

const sized = (path: string, bytes: number, limit: number) => ({
	path,
	bytes: numberText(bytes),
	limit: numberText(limit),
});

////////////////////////////////
//  Constants

/** Raw or resolved path. */
export const FILE_REFUSALS = {
	missing: (path: string) => failure("missing", fileMissing({ path }), fileMissingFix),
	exists: (path: string) => failure("exists", fileExists({ path }), fileExistsFix),
	notFile: (path: string) => failure("notFile", fileNotFile({ path }), fileNotFileFix),
	notFolder: (path: string) => failure("notFolder", fileNotFolder({ path }), fileNotFolderFix),
	outsideRoot: (path: string) => failure("outsideRoot", fileOutsideRoot({ path }), fileOutsideRootFix),
	secretFile: (path: string) => failure("secretFile", fileSecret({ path }), fileSecretFix),
	notRead: (path: string) => failure("notRead", fileNotRead({ path }), fileNotReadFix),
	changedSinceRead: (path: string) =>
		failure("changedSinceRead", fileChangedSinceRead({ path }), fileChangedSinceReadFix),
	partialRead: (path: string) => failure("partialRead", filePartialRead({ path }), filePartialReadFix),
	editNotFound: (path: string) => failure("editNotFound", fileEditNotFound({ path }), fileEditNotFoundFix),
	editNotUnique: (path: string, count: number) =>
		failure("editNotUnique", fileEditNotUnique({ path, count: numberText(count) }), fileEditNotUniqueFix),
	editNoChange: (path: string) => failure("editNoChange", fileEditNoChange({ path }), fileEditNoChangeFix),
	mixedEndings: (path: string) => failure("mixedEndings", fileMixedEndings({ path }), fileMixedEndingsFix),
	tooLarge: (path: string, bytes: number, limit: number) =>
		failure("tooLarge", fileTooLarge(sized(path, bytes, limit)), fileTooLargeFix),
	textTooLarge: (path: string, bytes: number, limit: number) =>
		failure("tooLarge", fileTextTooLarge(sized(path, bytes, limit)), fileTooLargeFix),
	binary: (path: string) => failure("binary", fileBinary({ path }), fileBinaryFix),
	notUtf8: (path: string) => failure("notUtf8", fileNotUtf8({ path }), fileNotUtf8Fix),
	nullCharacter: (path: string) => failure("nullCharacter", fileNullCharacter({ path }), fileNullCharacterFix),
	unpairedSurrogates: (path: string) =>
		failure("unpairedSurrogates", fileUnpairedSurrogates({ path }), fileUnpairedSurrogatesFix),
	badPattern: (reason: string) => failure("badPattern", fileBadPattern({ reason }), fileBadPatternFix),
	/** Filesystem error code. */
	ioFailed: (path: string, code: string) => failure("ioFailed", fileIoFailed({ path, code }), fileIoFailedFix),
} as const;
