// Tools that changed since the model was shown them: the difference, and the calls the engine answers about it.

import { canonicalJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { ToolAnswer, ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { Reminder } from "@nyaaai/contract/shapes/reminder";
import { collapseSpace, headOf } from "@nyaaai/contract/text";
import {
	driftChanged,
	driftNew,
	driftRemoved,
	markChanged,
	markNew,
	reloadCurrent,
	reloadDone,
	reloadTools,
	searchFull,
	searchLine,
	searchMarked,
	searchNames,
	searchReloadHint,
	searchRemoved,
	searchTools,
	toolAdded,
	toolChanged,
	toolRemoved,
	toolStaleFix,
	toolStaleNoReloadFix,
	toolsChanged,
	unknownTool,
} from "../prompts";
import { cleanSchema } from "../schemaProjection";
import { refusal, type Tool } from "./tools";

////////////////////////////////
//  Interfaces & Types

/** The live tools against the shown ones, by name. */
export interface Drift {
	added: string[];
	changed: string[];
	removed: string[];
}

type Listed = ReadonlyMap<string, Tool>;

////////////////////////////////
//  Constants

const SUMMARY_CHARS = 160;

export const SEARCH_TOOLS: ToolListing = {
	name: "search_tools",
	description: searchTools,
	inputSchema: {
		type: "object",
		properties: { names: { type: "array", items: { type: "string" }, description: searchNames } },
		additionalProperties: false,
	},
	searches: true,
};

export const RELOAD_TOOLS: ToolListing = {
	name: "reload_tools",
	description: reloadTools,
	inputSchema: { type: "object", properties: {}, additionalProperties: false },
	reloads: true,
};

/** The listings a consumer mounts for tools that change while a conversation is hot. */
export const CATALOG_TOOLS: readonly ToolListing[] = [SEARCH_TOOLS, RELOAD_TOOLS];

////////////////////////////////
//  Functions & Helpers

export function driftOf(shown: Listed, live: Listed): Drift {
	const drift: Drift = { added: [], changed: [], removed: [] };
	if (shown === live) return drift;
	for (const [name, tool] of live) {
		const held = shown.get(name);
		if (held === undefined) drift.added.push(name);
		else if (held.shape !== tool.shape) drift.changed.push(name);
	}
	for (const name of shown.keys()) if (!live.has(name)) drift.removed.push(name);
	return drift;
}

export const drifted = (drift: Drift): boolean => drift.added.length + drift.changed.length + drift.removed.length > 0;

/** A shown tool the model can still call that has the trait, shown and live. */
function callable(shown: Listed, live: Listed, has: (listing: ToolListing) => boolean): string | undefined {
	for (const [name, tool] of shown) {
		const now = live.get(name);
		if (has(tool.listing) && now !== undefined && now.shape === tool.shape && has(now.listing)) return name;
	}
	return undefined;
}

const reloadOf = (shown: Listed, live: Listed) => callable(shown, live, (listing) => listing.reloads === true);

/** The floating line while the lists differ: each count above zero. */
export function driftReminder(shown: Listed, live: Listed, drift: Drift): Reminder | undefined {
	const counts: string[] = [];
	if (drift.added.length > 0) counts.push(driftNew({ count: numberText(drift.added.length) }));
	if (drift.changed.length > 0) counts.push(driftChanged({ count: numberText(drift.changed.length) }));
	if (drift.removed.length > 0) counts.push(driftRemoved({ count: numberText(drift.removed.length) }));
	if (counts.length === 0) return undefined;
	const next = callable(shown, live, (listing) => listing.searches === true);
	return {
		key: "tools",
		lines: [toolsChanged({ counts: counts.join(", ") })],
		...(next === undefined ? {} : { next }),
	};
}

/** The refusal of a call the shown list no longer answers for: its tool changed, left, or came since. */
export function staleRefusal(name: string, shown: Listed, live: Listed, drift: Drift): ToolAnswer | undefined {
	const stale =
		(drift.changed.includes(name) && (["toolChanged", toolChanged({ name })] as const)) ||
		(drift.removed.includes(name) && (["toolRemoved", toolRemoved({ name })] as const)) ||
		(drift.added.includes(name) && (["toolAdded", toolAdded({ name })] as const));
	if (stale === false) return undefined;
	const reload = reloadOf(shown, live);
	return refusal(stale[0], stale[1], reload === undefined ? toolStaleNoReloadFix : toolStaleFix({ reload }));
}

/** A description's first line of prose. */
function summaryOf(description: string): string {
	for (const line of description.split("\n")) {
		const text = collapseSpace(line);
		if (text !== "" && !text.startsWith("#")) return headOf(text, SUMMARY_CHARS);
	}
	return "";
}

/** The names a search asks for; none asks for every tool. */
function namesOf(input: unknown): string[] {
	const names = (input as { names?: unknown } | null)?.names;
	return Array.isArray(names) ? names.filter((name): name is string => typeof name === "string") : [];
}

/** The live tools, each on a line, what drifted first; or the named ones in full. */
export function searchAnswer(input: unknown, shown: Listed, live: Listed, drift: Drift): ToolAnswer {
	const marked = (name: string): boolean => drift.added.includes(name) || drift.changed.includes(name);
	const titleOf = (name: string): string => {
		if (drift.added.includes(name)) return searchMarked({ name, mark: markNew });
		return drift.changed.includes(name) ? searchMarked({ name, mark: markChanged }) : name;
	};
	const reload = drift.added.length + drift.changed.length > 0 ? reloadOf(shown, live) : undefined;
	const hint = reload === undefined ? undefined : searchReloadHint({ reload });
	const names = namesOf(input);
	const blocks: string[] = [];
	if (names.length === 0) {
		// A cut answer keeps its head, so what drifted leads.
		if (hint !== undefined) blocks.push(hint);
		const lines = drift.removed.length > 0 ? [searchRemoved({ names: drift.removed.join(", ") })] : [];
		const tools = [...live.values()].map(({ listing }) => listing);
		const ordered = [...tools.filter(({ name }) => marked(name)), ...tools.filter(({ name }) => !marked(name))];
		for (const { name, description } of ordered)
			lines.push(searchLine({ title: titleOf(name), summary: summaryOf(description) }));
		blocks.push(lines.join("\n"));
		return { status: "ok", result: { text: blocks.join("\n\n"), isError: false } };
	}
	for (const name of names) {
		const tool = live.get(name);
		blocks.push(
			tool === undefined
				? unknownTool({ name })
				: searchFull({
						title: titleOf(name),
						description: tool.listing.description,
						schema: canonicalJson(cleanSchema(tool.listing.inputSchema)),
					}),
		);
	}
	if (hint !== undefined) blocks.push(hint);
	return { status: "ok", result: { text: blocks.join("\n\n"), isError: false } };
}

export function reloadAnswer(drift: Drift): ToolAnswer {
	return { status: "ok", result: { text: drifted(drift) ? reloadDone : reloadCurrent, isError: false } };
}
