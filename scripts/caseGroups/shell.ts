import { z } from "@nyaaai/contract/shape";
import { shellLine } from "@nyaaai/process/shell";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { shellCases } from "../caseSources/shell";

export const shell = caseGroup("shell", {
	kinds: {
		line: kind(
			z.object({ program: z.string(), args: z.array(z.string()), cwd: z.string().exactOptional() }),
			z.object({ line: z.string() }),
			({ program, args, cwd }) => ({ line: shellLine(program, args, cwd) }),
		),
	},
	sources: casesFor("shell", shellCases),
});
