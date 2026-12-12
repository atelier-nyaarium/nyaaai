// Check prompts and schema.

import { Pattern } from "@nyaaai/contract/pattern";
import type { Json } from "@nyaaai/contract/schemaExport";
import { z } from "@nyaaai/contract/shape";
import type { PromptSection } from "@nyaaai/contract/shapes/conversation";
import { testerCacheOpening, testerCacheSample, testerSystem } from "../prompts";

////////////////////////////////
//  Constants

/** The recovered answer names the 2nd line. */
export const RECOVERED = Pattern.compile("\\bbar\\b", "i");

/** A schema answer mentions oceans. */
export const OCEANIC = Pattern.compile("ocean", "i");

/** The Cache conversation's follow-ups, one per `FolderSession` method. */
export const CACHE_QUESTIONS = ["retry", "lost", "recoverCrash", "scheduleReattach", "quiet"];

/** The tester's own system prompt; no host section or rule reaches a test. */
export const TESTER_SYSTEM: readonly PromptSection[] = [{ title: "Instructions", body: testerSystem }];

export const OceanSchema = z.object({
	mood: z.string().describe(`The mood of the assistant in 1 word. Like, happy, sad, etc.`),
	response: z
		.string()
		.describe(`One random fact about oceans, depending on the mood selected. Always include the word "ocean".`),
	favoriteNumber: z.number().describe(`Jokes on you, your favorite number is 42!`),
});

/** What the Schema check sends; Rust holds it generated. */
export const OCEAN_SCHEMA = z.toJSONSchema(OceanSchema) as Record<string, Json>;

////////////////////////////////
//  Functions & Helpers

/** A fresh session line keeps a retest off earlier caches. */
export const cacheOpening = (session: string): string => testerCacheOpening({ session, sample: testerCacheSample });
