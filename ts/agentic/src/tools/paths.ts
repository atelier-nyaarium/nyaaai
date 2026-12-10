// Path refusals every pack shares.

import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import type { Unresolved } from "@nyaaai/process/paths";
import {
	fileIoFailed,
	fileIoFailedFix,
	fileMissing,
	fileMissingFix,
	fileNotFolder,
	fileNotFolderFix,
	fileOutsideRoot,
	fileOutsideRootFix,
} from "../prompts";

////////////////////////////////
//  Functions & Helpers

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

////////////////////////////////
//  Constants

/** Raw or resolved path. */
export const PATH_REFUSALS = {
	missing: (path: string) => failure("missing", fileMissing({ path }), fileMissingFix),
	notFolder: (path: string) => failure("notFolder", fileNotFolder({ path }), fileNotFolderFix),
	outsideRoot: (path: string) => failure("outsideRoot", fileOutsideRoot({ path }), fileOutsideRootFix),
	/** Filesystem error code. */
	ioFailed: (path: string, code: string) => failure("ioFailed", fileIoFailed({ path, code }), fileIoFailedFix),
} as const;

////////////////////////////////
//  Functions

/** Why `raw` did not resolve, as the model reads it. */
export function unresolvedRefusal(raw: string, why: Unresolved): ToolFailure {
	switch (why) {
		case "noRoot":
			return PATH_REFUSALS.missing(raw);
		case "unreadable":
			return PATH_REFUSALS.ioFailed(raw, why);
		default:
			return PATH_REFUSALS.outsideRoot(raw);
	}
}
