// What the calls of a folded history touched.

import type { HistoryCall, HistoryRead, HistoryRun, VisibleFile } from "@nyaaai/contract/shapes/history";
import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import { resultElided } from "../prompts";
import { callKey } from "./entries";

////////////////////////////////
//  Interfaces & Types

interface Range {
	from: number;
	to: number;
}

/** What pages of one hash showed of a file. */
interface Pages {
	hash: string;
	ranges: Range[];
	/** The file's last line, once a page reached it. */
	last?: number;
}

////////////////////////////////
//  Functions & Helpers

export const fileKey = (scope: string | undefined, file: string): string => `file:${scope ?? ""}:${file}`;

/** Names what a read saw. A written or held file names nothing. */
export function resourceKey(effect: CallEffect | undefined): string | undefined {
	if (effect?.kind === "read") return fileKey(effect.scope, effect.file);
	return effect?.kind === "resource" ? effect.key : undefined;
}

export const callsOf = (step: HistoryRun["steps"][number]): HistoryCall[] =>
	step.parts.filter((part): part is HistoryCall => part.kind === "call");

/**
 * Call keys of reads a later call made stale: the file was written, or read again over a range holding this one.
 * The last step of `current` is left alone, since no request has carried it. So is a result no longer than its placeholder.
 * A failed read and an elided one count for nothing. A write counts whatever its call came to.
 */
export function staleReads(
	runs: readonly HistoryRun[],
	elided: ReadonlySet<string>,
	current: string | undefined,
): string[] {
	const written = new Set<string>();
	const later = new Map<string, { from: number; to: number }[]>();
	const stale: string[] = [];
	for (const run of runs.toReversed()) {
		for (const [back, step] of run.steps.toReversed().entries()) {
			const unseen = run.runId === current && back === 0;
			for (const call of callsOf(step).toReversed()) {
				const { effect } = call;
				if (effect?.kind === "written") {
					for (const file of effect.files) written.add(fileKey(effect.scope, file));
					continue;
				}
				if (call.isError || effect?.kind !== "read" || elided.has(callKey(step.id, call.index))) continue;
				const key = fileKey(effect.scope, effect.file);
				const reads = later.get(key) ?? [];
				const covered = reads.some((range) => range.from <= effect.from && effect.to <= range.to);
				const saves = call.result.length > resultElided.length;
				if (!unseen && saves && (written.has(key) || covered)) stale.push(callKey(step.id, call.index));
				later.set(key, [...reads, { from: effect.from, to: effect.to }]);
			}
		}
	}
	return stale;
}

/** Whether ranges, joined, run from line 1 through `last`. */
function spans(ranges: readonly Range[], last: number): boolean {
	let reach = 0;
	for (const range of ranges.toSorted((a, b) => a.from - b.from)) {
		if (range.from > reach + 1) return false;
		reach = Math.max(reach, range.to);
	}
	return reach >= last;
}

/**
 * The files in view: each whole or in part, with its hash and the tags of calls held on it.
 * Pages of one unchanged hash add up: from line 1 through the last line they make the file whole.
 * A write takes its files out of view, then puts back what it says the model now sees. One that failed puts nothing back.
 */
export function visibleFilesOf(
	runs: readonly HistoryRun[],
	elided: ReadonlySet<string>,
	restored: readonly HistoryRead[] = [],
): VisibleFile[] {
	const visible = new Map<string, VisibleFile>();
	const paged = new Map<string, Pages>();
	const scoped = (scope: string | undefined) => (scope === undefined ? {} : { scope });
	const seen = (
		file: string,
		scope: string | undefined,
		whole: boolean,
		hash: string | undefined,
		page?: Range & { end?: true },
	) => {
		const key = fileKey(scope, file);
		const prior = visible.get(key);
		const held = paged.get(key);
		const pages: Pages | undefined =
			hash === undefined ? undefined : held?.hash === hash ? held : { hash, ranges: [] };
		if (pages === undefined) paged.delete(key);
		else {
			if (page !== undefined) pages.ranges.push({ from: page.from, to: page.to });
			if (page?.end === true) pages.last = page.to;
			paged.set(key, pages);
		}
		const joined = pages?.last !== undefined && spans(pages.ranges, pages.last);
		visible.set(key, {
			file,
			...scoped(scope),
			whole: whole || joined || (hash !== undefined && hash === prior?.hash && prior.whole),
			...(hash === undefined ? {} : { hash }),
			...(prior?.held === undefined ? {} : { held: prior.held }),
		});
	};
	const held = (file: string, scope: string | undefined, tags: readonly string[]) => {
		const key = fileKey(scope, file);
		const prior = visible.get(key);
		const all = [...(prior?.held ?? [])];
		for (const tag of tags) if (!all.includes(tag)) all.push(tag);
		visible.set(key, { file, ...scoped(scope), whole: false, ...prior, held: all });
	};
	for (const read of restored)
		if (!read.isError && read.effect?.kind === "read")
			seen(read.effect.file, read.effect.scope, read.effect.whole === true, read.effect.hash, read.effect);
	for (const run of runs) {
		for (const step of run.steps) {
			for (const call of callsOf(step)) {
				const { effect } = call;
				if (effect === undefined || elided.has(callKey(step.id, call.index))) continue;
				if (effect.kind === "held") held(effect.file, effect.scope, effect.tags);
				if (effect.kind === "read" && !call.isError)
					seen(effect.file, effect.scope, effect.whole === true, effect.hash, effect);
				if (effect.kind !== "written") continue;
				for (const file of effect.files) {
					const key = fileKey(effect.scope, file);
					const tags = visible.get(key)?.held;
					visible.delete(key);
					paged.delete(key);
					if (tags !== undefined)
						visible.set(key, { file, ...scoped(effect.scope), whole: false, held: tags });
					const view = call.isError ? undefined : effect.views?.find((view) => view.file === file);
					if (view !== undefined) seen(file, effect.scope, view.whole, view.hash);
				}
			}
		}
	}
	return [...visible.values()];
}
