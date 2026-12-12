// Cached conversation prefixes.

import { fingerprint } from "@nyaaai/contract/fingerprint";
import { canonicalJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import { reminderRule } from "@nyaaai/contract/prompts";
import type { ConversationOptions } from "@nyaaai/contract/shapes/conversation";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type { CanonicalRequest, ToolSpec } from "@nyaaai/contract/shapes/step";
import type { FrontSentEntry, Thread } from "@nyaaai/contract/shapes/thread";
import { promptSection, systemProse, systemTools } from "../prompts";
import { entryId, entryRun, knownEntries, rewoundRuns, standingOf } from "../thread/entries";
import { type Tool, toolSpecs, toolsOf } from "./tools";

////////////////////////////////
//  Interfaces & Types

/** Prefix reset reasons. */
export type ColdReason = "first" | "reload" | "rewritten" | "fixed" | "expired" | "unmatched";

/** Frozen at a cold point; calls check against it. */
export interface Front {
	system: readonly string[];
	tools: readonly ToolSpec[];
	listed: ReadonlyMap<string, Tool>;
}

/** Prefix metadata stored in the record. */
export interface StandingFront {
	/** Fingerprint of the sent front. */
	hash: string;
	/** Fixed request inputs. */
	fixed: string;
	lifetimeMs: number;
	at: number;
}

/** Cached prefix recorded on the thread. */
export interface FrontRecord {
	standing: StandingFront | undefined;
	/** Prefix history changed since it was sent. */
	rewritten: boolean;
	/** Latest step using the standing front. */
	lastStepAt: number | undefined;
}

export interface ColdInput {
	standing: StandingFront | undefined;
	rewritten: boolean;
	lastStepAt: number | undefined;
	now: number;
	/** Current model, route, cache, and schema. */
	fixed: string;
	/** Fingerprints of held and live fronts. */
	held: string | undefined;
	live: string;
	reload: boolean;
}

////////////////////////////////
//  Constants

/** Default explicit lifetime. */
const SHORT_LIFETIME_MS = 300_000;
const LONG_LIFETIME_MS = 3_600_000;

/** Longer defaults avoid rereading history too soon. */
export const DEFAULT_CACHE_LIFETIME_MS = LONG_LIFETIME_MS;

////////////////////////////////
//  Functions & Helpers

/** A pinned item as the top holds it. */
export const pinnedText = (item: PinnedItem): string => item.lines.filter((line) => line !== "").join("\n");

/** The pinned items no mode item shares a key with. */
export function loosePinned({ mode, pinned = [] }: Pick<ConversationOptions, "mode" | "pinned">): PinnedItem[] {
	const keys = new Set(mode?.kept.map((item) => item.key));
	return pinned.filter((item) => !keys.has(item.key));
}

/** Mode items first, then loose pinned items. */
export const topOf = (options: Pick<ConversationOptions, "mode" | "pinned">): PinnedItem[] => [
	...(options.mode?.kept ?? []),
	...loosePinned(options),
];

/** Sections, rules, reminder legend, then the top. */
export function systemOf(options: ConversationOptions): string[] {
	const own = options.sections === undefined ? [systemProse, systemTools] : options.sections.map(promptSection);
	const legend = options.reminders === true ? [reminderRule] : [];
	const top = topOf(options)
		.map(pinnedText)
		.filter((text) => text !== "");
	return [...own, ...options.rules.map(promptSection), ...legend, ...top];
}

export function frontOf(options: ConversationOptions): Front {
	return { system: systemOf(options), tools: toolSpecs(options.tools), listed: toolsOf(options.tools) };
}

/** Uses request, model, then default lifetime. */
export function cacheLifetimeMs(ask: CanonicalRequest["cache"], foundMs?: number): number {
	if (ask.kind === "explicit") return ask.ttl === "1h" ? LONG_LIFETIME_MS : SHORT_LIFETIME_MS;
	return foundMs ?? DEFAULT_CACHE_LIFETIME_MS;
}

/** Model, route, cache, and answer schema. */
export function fixedFingerprint(
	request: Pick<CanonicalRequest, "model" | "cache" | "schema">,
	route: string,
	lifetimeMs: number,
): string {
	const schema = request.schema === undefined ? [] : [request.schema.name, canonicalJson(request.schema.json)];
	return fingerprint([request.model, route, request.cache.kind, numberText(lifetimeMs), ...schema]);
}

export function frontFingerprint(front: Pick<Front, "system" | "tools">, fixed: string): string {
	return fingerprint([fixed, canonicalJson(front.tools), ...front.system]);
}

/** Tracks history changes that invalidate the prefix. */
export function historyShape(thread: Thread, through?: string): string {
	const { summary, covers } = standingOf(thread);
	const rewound = rewoundRuns(thread);
	const covered = new Set(covers.runs);
	const runs = new Set<string>();
	for (const entry of knownEntries(thread)) {
		if (through !== undefined && entryId(entry) === through) break;
		const run = entryRun(entry);
		if (run !== undefined && !rewound.has(run) && !covered.has(run)) runs.add(run);
	}
	return fingerprint([summary?.id ?? "", canonicalJson(covers), ...runs]);
}

/** A rewound marker does not invalidate its earlier steps. */
export function frontRecord(thread: Thread): FrontRecord {
	const rewound = rewoundRuns(thread);
	let sent: FrontSentEntry | undefined;
	let lastStepAt: number | undefined;
	let sending = false;
	for (const entry of knownEntries(thread)) {
		if (entry.kind === "frontSent") {
			sending = !rewound.has(entry.runId);
			if (sending) [sent, lastStepAt] = [entry, undefined];
		}
		if (entry.kind === "step" && sending) lastStepAt = Math.max(lastStepAt ?? entry.at, entry.at);
	}
	if (sent === undefined) return { standing: undefined, rewritten: false, lastStepAt };
	const { front, fixed, lifetimeMs, at, history, id } = sent;
	return {
		standing: { hash: front, fixed, lifetimeMs, at },
		rewritten: history !== historyShape(thread, id),
		lastStepAt,
	};
}

/** Undefined while the recorded prefix remains valid. */
export function coldReason(p: ColdInput): ColdReason | undefined {
	if (p.standing === undefined) return "first";
	if (p.reload) return "reload";
	if (p.rewritten) return "rewritten";
	if (p.fixed !== p.standing.fixed) return "fixed";
	const last = Math.max(p.standing.at, p.lastStepAt ?? p.standing.at);
	if (p.now - last > p.standing.lifetimeMs) return "expired";
	if (p.held !== p.standing.hash && p.live !== p.standing.hash) return "unmatched";
	return undefined;
}
