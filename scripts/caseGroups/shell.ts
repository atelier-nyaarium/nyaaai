import { chmodSync } from "node:fs";
import path from "node:path";
import { z } from "@nyaaai/contract/shape";
import { findShell, shellLine } from "@nyaaai/process/shell";
import { TMP_MARK } from "@nyaaai/testkit/caseContext";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { plant } from "@nyaaai/testkit/tree";
import { shellCases } from "../caseSources/shell";

////////////////////////////////
//  Shapes

const Shell = z.object({ name: z.string(), program: z.string(), args: z.array(z.string()) });

export const shell = caseGroup("shell", {
	kinds: {
		line: kind(
			z.object({ program: z.string(), args: z.array(z.string()), cwd: z.string().exactOptional() }),
			z.object({ line: z.string() }),
			({ program, args, cwd }) => ({ line: shellLine(program, args, cwd) }),
		),

		/** A planted folder, its `bash` executable or not. */
		find: kind(
			z.object({ path: z.string(), executable: z.boolean() }),
			z.object({ shell: Shell }),
			async (input, context) => {
				const tmp = context.tmp();
				const file = path.join(tmp, "bin", "bash");
				plant(tmp, [{ path: "bin/bash", text: "" }]);
				chmodSync(file, input.executable ? 0o755 : 0o644);
				const shell = await findShell({ PATH: input.path.replaceAll(TMP_MARK, tmp) });
				return { shell: { ...shell, args: [...shell.args] } };
			},
			{ context: true },
		),
	},
	sources: casesFor("shell", shellCases),
});
