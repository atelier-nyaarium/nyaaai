// The provider kinds cases run over.

import { PROVIDER_KINDS } from "@nyaaai/agentic/provider/entry";
import { ENTRY_RULES, type UrlKindName } from "@nyaaai/agentic/provider/entryRules";
import type { ProviderKindName } from "@nyaaai/contract/shapes/provider";

////////////////////////////////
//  Constants

/** Kinds whose entry may have a URL. */
export const URL_KINDS = PROVIDER_KINDS.filter((kind): kind is UrlKindName => ENTRY_RULES[kind].url !== undefined);

/** Kinds at their own address. */
export const HOSTED_KINDS = PROVIDER_KINDS.filter(
	(kind): kind is Exclude<ProviderKindName, UrlKindName> => ENTRY_RULES[kind].url === undefined,
);

/** Kinds whose URL is an origin. */
export const ORIGIN_KINDS = URL_KINDS.filter((kind) => ENTRY_RULES[kind].url?.form === "origin");

/** Kinds with a default URL. */
export const DEFAULT_URL_KINDS = URL_KINDS.filter((kind) => ENTRY_RULES[kind].url?.required === false);
