// Windows launch lines and shells.

import { z } from "@nyaaai/contract/shape";
import { launchLine, windowsShell } from "@nyaaai/process/windows";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { windowsCases } from "../caseSources/windows";

////////////////////////////////
//  Group

export const windows = caseGroup("windows", {
	kinds: {
		/** A shim runs through cmd.exe. */
		launchLine: kind(
			z.object({
				program: z.string(),
				args: z.array(z.string()),
				windows: z.boolean(),
				comSpec: z.string(),
			}),
			z.object({
				program: z.string(),
				args: z.array(z.string()),
				verbatim: z.boolean().exactOptional(),
			}),
			(input) => launchLine(input.program, input.args, input.windows, input.comSpec),
		),
		/** The shell a command line runs in. */
		shell: kind(
			z.object({
				env: z.record(z.string(), z.string()),
				exists: z.array(z.string()),
				preferred: z.string().exactOptional(),
			}),
			z.object({
				name: z.string(),
				program: z.string(),
				args: z.array(z.string()),
			}),
			async (input) => {
				const found = new Set(input.exists);
				const shell = await windowsShell(input.env, async (file) => found.has(file), input.preferred);
				return { ...shell, args: [...shell.args] };
			},
		),
	},
	sources: casesFor("windows", windowsCases),
});
