// What an entry of each kind may carry.

import type { ProviderKindName, ProviderPlan } from "@nyaaai/contract/shapes/provider";

////////////////////////////////
//  Interfaces & Types

export interface EntryRule {
	/** None: an entry has no URL. `origin` takes no path; `base` keeps it. */
	readonly url?: { readonly form: "origin" | "base"; readonly required: boolean };
	/** An entry names one of these; none: it has no plan. */
	readonly plans: readonly { readonly plan: ProviderPlan; readonly extraUsage: boolean }[];
}

/** A kind whose entry may have a URL. */
export type UrlKindName = {
	[K in ProviderKindName]: (typeof RULES)[K] extends { url: object } ? K : never;
}[ProviderKindName];

////////////////////////////////
//  Constants

const RULES = {
	openrouter: { plans: [] },
	opencode: {
		plans: [
			{ plan: "go", extraUsage: true },
			{ plan: "payg", extraUsage: false },
		],
	},
	ollama: { url: { form: "origin", required: false }, plans: [] },
	lmstudio: { url: { form: "origin", required: false }, plans: [] },
	llamacpp: { url: { form: "origin", required: false }, plans: [] },
	compatible: { url: { form: "base", required: true }, plans: [] },
} as const satisfies Record<ProviderKindName, EntryRule>;

export const ENTRY_RULES: Readonly<Record<ProviderKindName, EntryRule>> = RULES;

////////////////////////////////
//  Functions & Helpers

/** The third field of the add form. */
export function formField(kind: ProviderKindName): "key" | "url" {
	return ENTRY_RULES[kind].url === undefined ? "key" : "url";
}
