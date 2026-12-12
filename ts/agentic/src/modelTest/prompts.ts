// Check prompts.

import { Pattern } from "@nyaaai/contract/pattern";
import type { Json } from "@nyaaai/contract/schemaExport";
import { z } from "@nyaaai/contract/shape";
import type { PromptSection } from "@nyaaai/contract/shapes/conversation";
import { testerCacheOpening, testerCacheSample, testerSystem } from "../prompts";

////////////////////////////////
//  Constants

/** Recovered answer names bar. */
export const RECOVERED = Pattern.compile("\\bbar\\b", "i");

/** Answer mentions ocean. */
export const OCEANIC = Pattern.compile("ocean", "i");

/** Cache prompt per method. */
export const CACHE_QUESTIONS = ["retry", "lost", "recoverCrash", "scheduleReattach", "quiet"];

/** Isolated tester system prompt. */
export const TESTER_SYSTEM: readonly PromptSection[] = [{ title: "Instructions", body: testerSystem }];

export const OceanSchema = z.object({
	mood: z.string().describe(`The mood of the assistant in 1 word. Like, happy, sad, etc.`),
	response: z
		.string()
		.describe(`One random fact about oceans, depending on the mood selected. Always include the word "ocean".`),
	favoriteNumber: z.number().describe(`Jokes on you, your favorite number is 42!`),
});

/** Schema generated in Rust. */
export const OCEAN_SCHEMA = z.toJSONSchema(OceanSchema) as Record<string, Json>;

////////////////////////////////
//  Functions & Helpers

/** Fresh sessions isolate retests. */
export const cacheOpening = (session: string): string => testerCacheOpening({ session, sample: testerCacheSample });
