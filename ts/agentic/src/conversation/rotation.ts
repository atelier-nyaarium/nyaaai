// What a rotation covers when history outgrows its pool, and the summary's size cap.

import type { HistoryMessages, HistoryRun, HistoryStep } from "@nyaaai/contract/shapes/history";
import type { Coverage, CoveredMessage, CoveredStep } from "@nyaaai/contract/shapes/thread";
import { cutAfter, cutBefore, headOf, isSpace, trimText } from "@nyaaai/contract/text";
import { callsOf, staleReads } from "../thread/effects";
import { callKey } from "../thread/entries";
import { messageText, stepTurn, turnsOf } from "../thread/fold";
import { type Budget, historyChars, type TokenEstimator } from "./budget";

////////////////////////////////
//  Interfaces & Types

export interface Rotation {
	/** Whole runs, then what leaves of the protected runs. */
	summarize: HistoryRun[];
	keep: HistoryRun[];
	/** Call keys whose results are left out. */
	elide: string[];
	runs: string[];
	steps: CoveredStep[];
	messages: CoveredMessage[];
}

////////////////////////////////
//  Constants

/** Sections a cap trims, first to last. */
const CUT_ORDER = ["Files and artifacts", "Current state", "Decisions"];
export const TRIMMED = "[trimmed]";
const TRIMMED_LINE = `${TRIMMED}\n`;
const LINE_FEED = 0x0a;

////////////////////////////////
//  Functions & Helpers

const runChars = (run: HistoryRun, elided: ReadonlySet<string>): number => historyChars(turnsOf([run], elided));

const stepChars = (step: HistoryStep, elided: ReadonlySet<string>): number => historyChars([stepTurn(step, elided)]);

const leads = (part: HistoryMessages): boolean => part.after === undefined && part.last !== true;

/** The last message a person sent. */
function lastMessageOf(runs: readonly HistoryRun[]): { runId: string; id: string } | undefined {
	for (const run of runs.toReversed()) {
		const said = run.messages.flatMap((part) => part.messages).findLast((message) => message.engine !== true);
		if (said !== undefined) return { runId: run.runId, id: said.id };
	}
	return undefined;
}

export function selectRun(run: HistoryRun, stepIds: ReadonlySet<string>, messageIds: ReadonlySet<string>): HistoryRun {
	return {
		runId: run.runId,
		messages: run.messages.flatMap((part) => {
			const messages = part.messages.filter((message) => messageIds.has(message.id));
			return messages.length === 0 ? [] : [{ ...part, messages }];
		}),
		steps: run.steps.filter((step) => stepIds.has(step.id)),
	};
}

export function withoutRun(run: HistoryRun, stepIds: ReadonlySet<string>, messageIds: ReadonlySet<string>): HistoryRun {
	const steps = new Set(run.steps.map((step) => step.id));
	for (const id of stepIds) steps.delete(id);
	const messages = new Set(run.messages.flatMap((part) => part.messages.map((message) => message.id)));
	for (const id of messageIds) messages.delete(id);
	return selectRun(run, steps, messages);
}

/** Stale reads, then oldest runs, then old steps. Keeps the current run's newest step and the last message. */
export function planRotation(
	runs: readonly HistoryRun[],
	budget: Budget,
	estimator: Pick<TokenEstimator, "estimate">,
	current: string,
	locked: readonly string[] = [],
	/** Prompt characters outside the runs. */
	carriedChars = 0,
): Rotation {
	const elide = [...new Set(locked)];
	const lockedKeys = new Set(elide);
	const fullSize = runs.reduce((sum, run) => sum + runChars(run, lockedKeys), 0);
	if (estimator.estimate(fullSize + carriedChars) <= budget.poolTokens)
		return { summarize: [], keep: [...runs], elide, runs: [], steps: [], messages: [] };

	const fits = (chars: number) => estimator.estimate(chars) <= budget.keepTokens;
	for (const key of staleReads(runs, lockedKeys, current)) if (!lockedKeys.has(key)) elide.push(key);
	const elided = new Set(elide);
	let chars = runs.reduce((sum, run) => sum + runChars(run, elided), 0);
	const lastMessage = lastMessageOf(runs);
	// No request has carried its results.
	const newest = runs.find((run) => run.runId === current)?.steps.at(-1)?.id;
	const summarize: HistoryRun[] = [];
	const removedRuns: string[] = [];
	const removedSteps: CoveredStep[] = [];
	const removedMessages: CoveredMessage[] = [];
	const removedStepIds = new Map<HistoryRun, Set<string>>();
	const removedMessageIds = new Map<HistoryRun, Set<string>>();
	const removeMessage = (run: HistoryRun, id: string, text: string) => {
		if (lastMessage !== undefined && run.runId === lastMessage.runId && id === lastMessage.id) return;
		const selected = removedMessageIds.get(run) ?? new Set<string>();
		if (selected.has(id)) return;
		selected.add(id);
		removedMessageIds.set(run, selected);
		removedMessages.push({ runId: run.runId, messageId: id });
		chars -= text.length;
	};

	for (const run of runs) {
		if (fits(chars)) break;
		if (run.runId === current || run.runId === lastMessage?.runId) continue;
		removedRuns.push(run.runId);
		summarize.push(run);
		chars -= runChars(run, elided);
	}

	for (const run of runs) {
		if (fits(chars)) break;
		if (run.runId !== current && run.runId !== lastMessage?.runId) continue;
		for (const [at, step] of run.steps.entries()) {
			if (fits(chars)) break;
			if (run.runId === current && step.id === newest) continue;
			const stepIds = removedStepIds.get(run) ?? new Set<string>();
			if (stepIds.has(step.id)) continue;
			stepIds.add(step.id);
			removedStepIds.set(run, stepIds);
			removedSteps.push({ runId: run.runId, stepId: step.id });
			chars -= stepChars(step, elided);
			for (const part of run.messages)
				if (part.after === step.id || (at === 0 && leads(part)))
					for (const message of part.messages) removeMessage(run, message.id, messageText(message));
		}
		if (fits(chars)) continue;
		for (const part of run.messages)
			for (const message of part.messages) removeMessage(run, message.id, messageText(message));
	}

	for (const run of runs) {
		if (removedRuns.includes(run.runId)) continue;
		const stepIds = removedStepIds.get(run);
		const messageIds = removedMessageIds.get(run);
		if (stepIds === undefined && messageIds === undefined) continue;
		const removed = selectRun(run, stepIds ?? new Set(), messageIds ?? new Set());
		if (runChars(removed, new Set()) > 0) summarize.push(removed);
	}

	const keep = runs.flatMap((run) => {
		if (removedRuns.includes(run.runId)) return [];
		const stepIds = removedStepIds.get(run);
		const messageIds = removedMessageIds.get(run);
		return stepIds === undefined && messageIds === undefined
			? [run]
			: [withoutRun(run, stepIds ?? new Set(), messageIds ?? new Set())];
	});
	return { summarize, keep, elide, runs: removedRuns, steps: removedSteps, messages: removedMessages };
}

function uniqueBy<T>(values: readonly T[], keyOf: (value: T) => string): T[] {
	const found = new Set<string>();
	return values.filter((value) => {
		const key = keyOf(value);
		if (found.has(key)) return false;
		found.add(key);
		return true;
	});
}

const stepKey = (step: CoveredStep): string => `${step.runId}\n${step.stepId}`;
const messageKey = (message: CoveredMessage): string => `${message.runId}\n${message.messageId}`;

/** The current run is affected when the plan adds anything. */
export function mergeCoverage(
	covers: Coverage,
	plan: Pick<Rotation, "elide" | "runs" | "steps" | "messages">,
	runs: readonly HistoryRun[],
	current: string,
): Coverage {
	const affectedRuns = new Set(covers.affectedRuns);
	for (const run of plan.runs) affectedRuns.add(run);
	for (const step of plan.steps) affectedRuns.add(step.runId);
	for (const message of plan.messages) affectedRuns.add(message.runId);
	const priorSteps = new Set(covers.steps.map(stepKey));
	const priorMessages = new Set(covers.messages.map(messageKey));
	if (
		plan.runs.length > 0 ||
		plan.steps.some((step) => !priorSteps.has(stepKey(step))) ||
		plan.messages.some((message) => !priorMessages.has(messageKey(message))) ||
		plan.elide.some((key) => !covers.elided.includes(key))
	)
		affectedRuns.add(current);
	for (const key of plan.elide) {
		const owner = runs.find((run) =>
			run.steps.some((step) => callsOf(step).some((call) => callKey(step.id, call.index) === key)),
		);
		if (owner !== undefined) affectedRuns.add(owner.runId);
	}
	return {
		runs: [...new Set([...covers.runs, ...plan.runs])],
		steps: uniqueBy([...covers.steps, ...plan.steps], stepKey),
		messages: uniqueBy([...covers.messages, ...plan.messages], messageKey),
		affectedRuns: [...affectedRuns],
		elided: [...new Set(plan.elide)],
	};
}

const sameList = <T>(left: readonly T[], right: readonly T[], same: (a: T, b: T) => boolean): boolean =>
	left.length === right.length && left.every((item, at) => same(item, right[at] as T));

/** In order. Affected runs do not count. */
export function sameCoverage(left: Coverage, right: Coverage): boolean {
	return (
		sameList(left.runs, right.runs, (a, b) => a === b) &&
		sameList(left.steps, right.steps, (a, b) => a.runId === b.runId && a.stepId === b.stepId) &&
		sameList(left.messages, right.messages, (a, b) => a.runId === b.runId && a.messageId === b.messageId) &&
		sameList(left.elided, right.elided, (a, b) => a === b)
	);
}

function withoutLeadingBreaks(text: string): string {
	let start = 0;
	while (start < text.length && text.charCodeAt(start) === LINE_FEED) start += 1;
	return text.slice(start);
}

function withoutTrailingBreaks(text: string): string {
	let end = text.length;
	while (end > 0 && text.charCodeAt(end - 1) === LINE_FEED) end -= 1;
	return text.slice(0, end);
}

const hardCut = (text: string, at: number): number => {
	const cut = cutBefore(text, at);
	return cut > 0 ? cut : cutAfter(text, at);
};

/** Prefers breaks past half the size. No empty chunk but for empty text. */
export function chunksOf(text: string, maxChars: number): string[] {
	const size = Math.max(1, Math.floor(maxChars));
	const chunks: string[] = [];
	let rest = text;
	while (rest.length > size) {
		const turnBreak = rest.lastIndexOf("\n\n", size);
		const lineBreak = rest.lastIndexOf("\n", size);
		const at = turnBreak >= size / 2 ? turnBreak : lineBreak >= size / 2 ? lineBreak : hardCut(rest, size);
		const chunk = withoutTrailingBreaks(rest.slice(0, at));
		if (chunk.length > 0) chunks.push(chunk);
		rest = withoutLeadingBreaks(rest.slice(at));
	}
	if (rest.length > 0 || chunks.length === 0) chunks.push(rest);
	return chunks;
}

function endTrimmed(text: string): string {
	let end = text.length;
	while (end > 0 && isSpace(text.charCodeAt(end - 1))) end -= 1;
	return text.slice(0, end);
}

/** Lines that open a section. None inside fenced code. */
function headingsOf(text: string): { start: number; end: number }[] {
	const headings: { start: number; end: number }[] = [];
	let fenced = false;
	for (let start = 0; start < text.length; ) {
		const feed = text.indexOf("\n", start);
		const end = feed < 0 ? text.length : feed + 1;
		if (text.startsWith("```", start)) fenced = !fenced;
		else if (!fenced && text.startsWith("## ", start)) headings.push({ start, end });
		start = end;
	}
	return headings;
}

/** Trims "Files and artifacts", "Current state", then "Decisions" to fit, then cuts the end. */
export function capSummaryToBudget(summary: string, maxSize: number): string {
	if (summary.length <= maxSize) return summary;
	const headings = headingsOf(summary);
	const first = headings[0];
	if (first === undefined) return headOf(summary, maxSize);
	const preamble = summary.slice(0, first.start);
	const parts = headings.map((heading, index) => ({
		heading: summary.slice(heading.start, heading.end),
		body: summary.slice(heading.end, headings[index + 1]?.start ?? summary.length),
	}));
	const joined = () => preamble + parts.map((part) => part.heading + part.body).join("");
	for (const title of CUT_ORDER) {
		for (const part of parts) {
			const excess = joined().length - maxSize;
			if (excess <= 0 || trimText(part.heading) !== `## ${title}` || part.body.length <= TRIMMED_LINE.length)
				continue;
			// The line feed before the marker counts.
			const keep = Math.max(0, part.body.length - excess - TRIMMED_LINE.length - 1);
			part.body = `${endTrimmed(headOf(part.body, keep))}${keep === 0 ? "" : "\n"}${TRIMMED_LINE}`;
		}
	}
	const capped = joined();
	return capped.length <= maxSize ? capped : headOf(capped, maxSize);
}
