import { cleanSchema, nullableOptionals, strictSchema, withoutNulls } from "@nyaaai/agentic/schemaProjection";
import { z } from "@nyaaai/contract/shape";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { schemaProjectionCases } from "../caseSources/schemaProjection";

export const schemaProjection = caseGroup("schemaProjection", {
	kinds: {
		/** `value` matters to `withoutNulls` alone. A schema strict mode cannot carry leaves `output` null. */
		project: kind(
			z.object({
				projection: z.enum(["clean", "nullable", "withoutNulls", "strict"]),
				schema: z.record(z.string(), z.unknown()),
				value: z.unknown(),
			}),
			z.object({ output: z.unknown() }),
			(input) => {
				switch (input.projection) {
					case "clean":
						return { output: cleanSchema(input.schema) };
					case "nullable":
						return { output: nullableOptionals(input.schema) };
					case "withoutNulls":
						return { output: withoutNulls(input.schema, input.value) ?? null };
					case "strict":
						return { output: strictSchema(input.schema) ?? null };
				}
			},
		),
	},
	sources: casesFor("schemaProjection", schemaProjectionCases),
});
