import { sortedTexts } from "@nyaaai/contract/order";
import { z } from "@nyaaai/contract/shape";
import { cliEnv, shellEnv } from "@nyaaai/process/env";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { envCases } from "../caseSources/env";

////////////////////////////////
//  Shapes

/** Every value present. */
const EnvMap = z.record(z.string(), z.string());

////////////////////////////////
//  Functions & Helpers

/** Both languages write the keys in one order. */
const sorted = (env: Record<string, string>): Record<string, string> => {
	const held: Record<string, string> = {};
	for (const name of sortedTexts(Object.keys(env))) held[name] = env[name] as string;
	return held;
};

////////////////////////////////
//  Group

export const env = caseGroup("env", {
	shapes: { EnvMap },
	kinds: {
		/** The whole environment less `deny`. */
		shell: kind(
			z.object({ base: EnvMap, deny: z.array(z.string()) }),
			z.object({ env: EnvMap }),
			({ base, deny }) => ({ env: sorted(shellEnv(base, deny)) }),
		),
		/** `kept` names, then `extras`, less `deny`. */
		cli: kind(
			z.object({
				base: EnvMap,
				kept: z.array(z.string()),
				extras: EnvMap,
				deny: z.array(z.string()),
				windows: z.boolean(),
			}),
			z.object({ env: EnvMap }),
			(input) => ({
				env: sorted(cliEnv(input.base, input.kept, input.extras, input.deny, input.windows)),
			}),
		),
	},
	sources: casesFor("env", envCases),
});
