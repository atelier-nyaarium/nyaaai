// Folds history that no longer fits into a summary, and runs the reads it still needs again.

import type { Ids } from "@nyaaai/contract/id";
import { canonicalJson, parseJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { AnswerSpec, CompactionModel, LiveFrame, ToolAnswer } from "@nyaaai/contract/shapes/conversation";
import type { Notice } from "@nyaaai/contract/shapes/health";
import type {
	History,
	HistoryMessage,
	HistoryRead,
	HistoryRun,
	HistoryStep,
	VisibleFile,
} from "@nyaaai/contract/shapes/history";
import type { ModelUse } from "@nyaaai/contract/shapes/model";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type {
	CallEffect,
	Coverage,
	CoveredStep,
	SkippedEntry,
	Spend,
	Thread,
	UsageEntry,
} from "@nyaaai/contract/shapes/thread";
import type { RestoredRead } from "@nyaaai/contract/shapes/threadEvent";
import type { CallTag } from "@nyaaai/contract/shapes/usage";
import { headOf, trimText } from "@nyaaai/contract/text";
import type { Scheduler } from "@nyaaai/contract/time";
import { type RunRoute, tooLong, tooLongNotice } from "../lifecycle/lifecycle";
import { COMPACTION } from "../models/uses";
import {
	historySummary,
	notRestored,
	resultElided,
	skillsCurrent,
	summaryInput,
	summaryRestore,
	summarySkills,
	summarySystem,
} from "../prompts";
import type { Candidates } from "../provider/resolver";
import { branchOf } from "../thread/branch";
import { callsOf, fileKey, visibleFilesOf } from "../thread/effects";
import { callKey, entryId, entryRun, knownEntries, placedEntries, ruled, rulesOf, runsAbove } from "../thread/entries";
import { historyOf, lastingOf, lastingText, readTurns, runOrder } from "../thread/fold";
import { added, spendOf } from "../thread/prune";
import { onBehalfOf } from "../usage/meter";
import { unfenced } from "./answer";
import { ask, questionParts } from "./ask";
import {
	type Budget,
	budgetOf,
	fixedTokensOf,
	floatingTokensOf,
	historyChars,
	limitOf,
	type Measured,
	type RequestSizer,
	type SizedView,
	tightest,
} from "./budget";
import type { ConversationEngine } from "./conversation";
import { pinnedText } from "./front";
import { asked, ended, endedAs, type RunEnded, type RunPort, refused, STOPPED } from "./port";
import { cutAnswer } from "./results";
import { capSummaryToBudget, chunkAt, mergeCoverage, planRotation, type Rotation, sameCoverage } from "./rotation";
import { checkedInput, type Tool } from "./tools";

////////////////////////////////
//  Interfaces & Types

export interface SummaryDeps {
	engine: ConversationEngine;
	scheduler: Scheduler;
	ids: Ids;
	/** The conversation's. */
	tag: CallTag;
	sizer: Pick<RequestSizer, "room" | "charsOf" | "copy">;
	signal: AbortSignal;
	/** Resolves when the asker is at rest. Every request waits for it. */
	ready?: () => Promise<void>;
	live?: (frame: LiveFrame) => void;
}

export interface SummaryWork {
	model: CompactionModel;
	/** The standing summary. */
	previous: string | undefined;
	runs: readonly HistoryRun[];
	elided: ReadonlySet<string>;
	/** Reads it may choose from, numbered from 1. */
	candidates: readonly string[];
	/** What the conversation's budget leaves a summary. */
	summaryTokens: number;
	/** The loaded skills it chooses from. */
	skills?: readonly string[];
}

/** What a summary came to. Every end holds what it cost. */
export type Summarized = {
	/** The steps that answered. */
	spend: Spend | undefined;
	/** Failed requests and skipped providers. */
	rows: (UsageEntry | SkippedEntry)[];
} & (
	| { end: "stopped" }
	| { end: "threw"; error: unknown }
	| { end: "failed"; notice: Notice }
	/** No text: it answered nothing usable. */
	/** `keep`: the loaded skills it named. Undefined: it named none it could read. */
	| { end: "done"; text: string | undefined; restore: number[]; keep?: string[]; maxChars: number }
);

/** A read the engine may run again. */
interface Read {
	tool: string;
	/** Of the tool it was held to. */
	shape: string;
	input: unknown;
	/** Names it: the tool, then its input. */
	text: string;
}

/** History a step may send, or how the run ended instead. */
export type Fitted = { history: History; floatingChars: number } | { ended: RunEnded };

////////////////////////////////
//  Constants

/** Of what a compaction may restore, for one pinned read. */
const PINNED_SHARE = 0.25;

/** Of the summary, for the reads it could not restore. */
const OMITTED_SHARE = 0.25;

const NONE = "None";

const TEXT = { type: "string" };

/** Of the pool, for loaded skills when a summary names none. */
const SKILLS_SHARE = 0.1;

const RESTORE = { restore: { type: "array", items: { type: "integer" } } };

const SKILLS = { skills: { type: "array", items: TEXT } };

////////////////////////////////
//  Functions & Helpers

const carried = ruled("carried", true);

function stepText(step: HistoryStep, elided: ReadonlySet<string>): string[] {
	const said = step.parts.flatMap((part) => (part.kind === "text" ? [part.text] : [])).join("");
	const calls = callsOf(step);
	return [
		...(said === "" ? [] : [`ASSISTANT: ${said}`]),
		...calls.map((call) => `TOOL CALL ${call.tool}: ${call.arguments}`),
		...calls.map((call) => {
			const result = elided.has(callKey(step.id, call.index)) ? resultElided : call.result;
			return `TOOL RESULT ${call.tool}: ${result}`;
		}),
	];
}

/** Keeps user text and lasting engine reminders, omitting passing ones. */
function messageLines(message: HistoryMessage): string[] {
	if (message.engine !== true) return [`USER: ${lastingText(message)}`];
	return lastingOf(message).length === 0 ? [] : [lastingText(message)];
}

/** Summarizer input keeps lasting reminders and omits thoughts. */
function turnsText(runs: readonly HistoryRun[], elided: ReadonlySet<string>): string {
	return runs
		.map((run) =>
			runOrder(run)
				.flatMap((item) => ("parts" in item ? stepText(item, elided) : item.messages.flatMap(messageLines)))
				.join("\n"),
		)
		.filter((text) => text !== "")
		.join("\n\n");
}

/** The summary, with the reads to restore and the skills to keep where it is asked for them. */
function answerOf(restores: boolean, skills: boolean): AnswerSpec {
	const properties = { summary: TEXT, ...(restores ? RESTORE : {}), ...(skills ? SKILLS : {}) };
	return {
		name: "summary",
		schema: { type: "object", properties, required: Object.keys(properties), additionalProperties: false },
	};
}

/** The loaded skills an answer names, each once. Undefined: it holds no list. */
function keptIn(answer: unknown, loaded: readonly string[]): string[] | undefined {
	const named = (answer as { skills?: unknown } | null | undefined)?.skills;
	if (!Array.isArray(named)) return undefined;
	return loaded.filter((skill) => named.includes(skill));
}

/** The summary an answer holds, also one its schema refused. */
function summaryIn(answer: unknown): string | undefined {
	const summary = (answer as { summary?: unknown } | null | undefined)?.summary;
	return typeof summary === "string" ? summary : undefined;
}

const orNone = (text: string): string => (text === "" ? NONE : text);

/** The most a slot holding `text` sends. */
const slotLength = (text: string): number => Math.max(text.length, NONE.length);

/** Asks the compaction model for one summary, in pieces when the turns outgrow its window. */
export async function summarized(d: SummaryDeps, work: SummaryWork): Promise<Summarized> {
	const { engine, scheduler, ids, sizer, signal, ready, live } = d;
	const { model, effort } = work.model;
	const rows: Summarized["rows"] = [];
	let spend: Spend | undefined;

	const routed = await ended(signal, () => engine.resolver.routes(model, COMPACTION));
	if (routed === undefined) return { end: "stopped", spend, rows };
	if ("error" in routed) return { end: "threw", error: routed.error, spend, rows };
	const routes = routed.value;
	if (!routes.ok) return { end: "failed", notice: refused(routes), spend, rows };

	const candidates = work.candidates.map((text, at) => `${numberText(at + 1)}. ${text}`).join("\n");
	const loaded = work.skills ?? [];
	const skills = loaded.map((skill) => `\`${skill}\``).join(", ");
	const tag = onBehalfOf(d.tag, "summary");
	/** One piece's question. Empty `turns` leaves its slot empty. */
	const questionOf = (maxChars: number, summary: string, turns: string, last: boolean) => {
		const restores = last && candidates !== "";
		const keeps = last && skills !== "";
		return {
			use: COMPACTION,
			tag,
			system: [
				{ title: "Summary", body: summarySystem({ budget: numberText(maxChars) }) },
				...(restores ? [{ title: "Restore", body: summaryRestore }] : []),
				...(keeps ? [{ title: "Skills", body: summarySkills({ skills }) }] : []),
			],
			text: summaryInput({ summary: orNone(summary), turns, candidates: orNone(last ? candidates : "") }),
			answer: answerOf(restores, keeps),
		};
	};
	/** The turns a piece may hold on a route, beside its summary. */
	const roomOf = (view: SizedView, maxChars: number, summary: string, last: boolean) =>
		sizer.room(view, questionParts(questionOf(maxChars, summary, "", last)));

	const previous = work.previous ?? "";
	const turns = trimText(turnsText(work.runs, work.elided));
	// A route counts when a piece beside the longest summary outgrows the summary it asks for, or holds every turn, and holds an empty slot.
	const counted = engine.lifecycle
		.begin()
		.sizing(routes.candidates)
		.map(({ view }) => ({ view, cap: sizer.charsOf(Math.min(work.summaryTokens, limitOf(view).outputTokens)) }))
		.filter(
			({ view, cap }) =>
				roomOf(view, cap, previous.padEnd(Math.max(cap, NONE.length)), true) >=
				Math.max(NONE.length, Math.min(cap, turns.length)),
		);
	if (counted.length === 0) return { end: "failed", notice: tooLongNotice(routes.candidates[0]), spend, rows };
	// Every counted route carries every piece, and has room for every summary.
	const maxChars = Math.min(...counted.map(({ cap }) => cap));
	const roomFor = (summary: string, last: boolean) =>
		Math.min(...counted.map(({ view }) => roomOf(view, maxChars, summary, last)));

	let summary = previous;
	let rest = turns;
	for (;;) {
		// Every counted route holds an empty slot, so the rest runs out on a last piece.
		const last = slotLength(rest) <= roomFor(summary, true);
		const cut = last ? { chunk: rest, rest: "" } : chunkAt(rest, roomFor(summary, false));
		rest = cut.rest;
		// A copy: the compaction model's tokenizer stays out of the run's estimate.
		const asking = ask(
			{ engine, scheduler, ids, sizer: sizer.copy() },
			{
				model,
				...(effort === undefined ? {} : { effort }),
				...questionOf(maxChars, summary, orNone(cut.chunk), last),
				signal,
				...(ready === undefined ? {} : { ready }),
				...(live === undefined ? {} : { live }),
			},
		);
		let answered: Awaited<typeof asking>;
		try {
			answered = await asking;
		} catch (error) {
			return { end: "threw", error, spend, rows };
		}
		const { result, thread } = answered;
		const entries = knownEntries(thread);
		for (const entry of entries) {
			if (carried(entry)) rows.push(entry);
			else spend = added(spend, spendOf(entry));
		}
		if (result.outcome === "stopped") return { end: "stopped", spend, rows };
		if (result.outcome === "failed") {
			const ending = entries.findLast((entry) => entry.kind === "notice");
			if (ending === undefined) throw new Error("A summary failed without a notice.");
			return { end: "failed", notice: ending.notice, spend, rows };
		}
		const refusedText = result.last ?? "";
		const text = summaryIn(result.answer) ?? summaryIn(parseJson(unfenced(refusedText))) ?? refusedText;
		if (trimText(text) === "") return { end: "done", text: undefined, restore: [], maxChars, spend, rows };
		if (last) {
			const { restore = [] } = (result.answer ?? {}) as { restore?: number[] };
			const keep = keptIn(result.answer, loaded);
			return { end: "done", text, restore, ...(keep === undefined ? {} : { keep }), maxChars, spend, rows };
		}
		summary = capSummaryToBudget(text, maxChars);
	}
}

/** A call the engine may run again, held to its tool's schema as it is now. */
function readOf(tools: ReadonlyMap<string, Tool>, name: string, argumentsText: string): Read | undefined {
	const tool = tools.get(name);
	if (tool === undefined || (tool.listing.restores !== true && tool.listing.pinned !== true)) return undefined;
	const checked = checkedInput(tool, argumentsText);
	if (!checked.ok) return undefined;
	const { shape } = tool;
	return { tool: name, shape, input: checked.input, text: `${name} ${canonicalJson(checked.input)}` };
}

/** Reads out of view after a compaction, each once, oldest first: every pinned one the record holds, and others it takes out now. */
function lostReads(
	thread: Thread,
	plan: Rotation,
	restored: readonly HistoryRead[],
	tools: ReadonlyMap<string, Tool>,
): { pinned: Read[]; others: Read[] } {
	const elided = new Set(plan.elide);
	const whole = new Set(
		visibleFilesOf(plan.keep, elided).flatMap((file) => (file.whole ? [fileKey(file.scope, file.file)] : [])),
	);
	const kept = new Set<string>();
	for (const run of plan.keep)
		for (const step of run.steps)
			for (const call of callsOf(step)) {
				if (call.isError || elided.has(callKey(step.id, call.index))) continue;
				const read = readOf(tools, call.tool, call.arguments);
				if (read !== undefined) kept.add(read.text);
				if (call.effect?.kind === "resource") kept.add(call.effect.key);
			}
	const pinned = new Map<string, Read>();
	const others = new Map<string, Read>();
	const add = (call: { tool: string; arguments: string; isError: boolean; effect?: CallEffect }) => {
		const { effect } = call;
		if (call.isError) return;
		if (effect?.kind === "read" && whole.has(fileKey(effect.scope, effect.file))) return;
		if (effect?.kind === "resource" && kept.has(effect.key)) return;
		const read = readOf(tools, call.tool, call.arguments);
		if (read === undefined || kept.has(read.text)) return;
		const lost = tools.get(call.tool)?.listing.pinned === true ? pinned : others;
		if (!lost.has(read.text)) lost.set(read.text, read);
	};
	// A pinned read one compaction missed is still in the record.
	for (const entry of knownEntries(thread)) {
		if (entry.kind !== "step") continue;
		for (const part of entry.parts) {
			if (part.kind !== "call" || part.result === undefined) continue;
			if (tools.get(part.tool)?.listing.pinned === true) add({ ...part, isError: part.result.isError });
		}
	}
	restored.forEach(add);
	for (const run of plan.summarize) for (const step of run.steps) callsOf(step).forEach(add);
	return { pinned: [...pinned.values()], others: [...others.values()] };
}

/**
 * Runs the reads in order until the run stops or the host fails; `left` names those that did not fit or run.
 * The first `pinned` are each cut to their share.
 */
async function restoredReads(
	p: RunPort,
	summaryId: string,
	reads: readonly Read[],
	pinned: number,
	restoreTokens: number,
	/** What stays in view. It decides what a host's read answers. */
	seen: VisibleFile[],
): Promise<{ restored: RestoredRead[]; left: Read[]; failure?: { error: unknown } }> {
	const { sizer } = p;
	const restored: RestoredRead[] = [];
	const left: Read[] = [];
	if (reads.length > 0) {
		try {
			await asked(p, () => p.host.seen(p.runId, seen));
		} catch (error) {
			return { restored, left: [...reads], failure: { error } };
		}
	}
	for (const [index, asking] of reads.entries()) {
		const { tool, shape, input } = asking;
		const id = callKey(summaryId, index);
		const argumentsText = canonicalJson(input);
		// A pinned read gets its share of the budget; a picked one, what the budget has left. Each less its own call.
		const room = Math.max(
			0,
			(index < pinned
				? sizer.charsOf(Math.floor(restoreTokens * PINNED_SHARE))
				: sizer.charsOf(restoreTokens) - historyChars(readTurns(restored))) -
				tool.length -
				argumentsText.length,
		);
		let sent = false;
		let answered: { value: ToolAnswer } | undefined;
		try {
			answered = await asked(p, () => {
				sent = true;
				return p.host.call(
					{ id, runId: p.runId, stepId: summaryId, index, tool, input, restores: true, shape, room },
					p.signal,
				);
			});
		} catch (error) {
			return { restored, left: [...left, ...reads.slice(index)], failure: { error } };
		}
		if (answered === undefined) {
			if (sent) await p.tell({ kind: "toolCancelled", id });
			return { restored, left: [...left, ...reads.slice(index)] };
		}
		const whole = answered.value;
		const { answer, shown } = index < pinned ? cutAnswer(whole, room) : { answer: whole, shown: 1 };
		const { result, effect } = answer;
		const read: RestoredRead = {
			id,
			callId: id,
			tool,
			arguments: argumentsText,
			text: result.text,
			isError: result.isError,
			...(effect === undefined ? {} : { effect }),
		};
		const over = sizer.estimate(historyChars(readTurns([...restored, read]))) > restoreTokens;
		if (over || shown === 0) left.push(asking);
		else restored.push(read);
	}
	return { restored, left };
}

/** Kept steps whose thoughts stood on what is gone. */
function keptThoughts(keep: readonly HistoryRun[]): CoveredStep[] {
	return keep.flatMap(({ runId, steps }) =>
		steps
			.filter((step) => step.thoughtsRetired !== true && step.parts.some((part) => part.kind === "thought"))
			.map((step) => ({ runId, stepId: step.id })),
	);
}

/** The loaded skills that stay when a summary names none: the newest that fit `room`. */
function fittingSkills(loaded: readonly PinnedItem[], room: number): string[] {
	let over = loaded.reduce((sum, item) => sum + pinnedText(item).length, 0) - room;
	return loaded.flatMap((item) => {
		if (over <= 0) return item.skill ?? [];
		over -= pinnedText(item).length;
		return [];
	});
}

/** What a summary cost when no summary lands. */
function spentRow(d: { ids: Ids; scheduler: Scheduler }, model: string, spend: Spend): UsageEntry {
	return { kind: "usage", id: d.ids.newId(), at: d.scheduler.nowMs(), ...spend, model, purpose: "summary" };
}

/** Covers what the plan removes, with a summary and the reads still needed. Answers how the run ended, if it did. */
async function compact(
	p: RunPort,
	thread: Thread,
	history: History,
	plan: Rotation,
	covers: Coverage,
	budget: Budget,
	tools: ReadonlyMap<string, Tool>,
): Promise<RunEnded | undefined> {
	const { runId, ids, scheduler, sizer, signal } = p;
	const head = history.head === undefined ? {} : { after: history.head };
	const dropped = async () => {
		await p.land({ kind: "rotation", id: ids.newId(), runId, at: scheduler.nowMs(), covers, ...head });
		await p.land({
			kind: "notice",
			id: ids.newId(),
			runId,
			at: scheduler.nowMs(),
			notice: { kind: "historyDropped" },
		});
		return undefined;
	};

	const chosen = await asked(p, async () => (await p.host.compactor?.()) ?? null);
	if (chosen === undefined) return STOPPED;
	const model = chosen.value;
	if (model === null) return dropped();

	const elided = new Set(plan.elide);
	const { pinned, others } = lostReads(thread, plan, history.restored, tools);
	const loaded = p.fronts.skills();
	const made = await p.quiet(() =>
		summarized(
			{
				engine: p.engine,
				scheduler,
				ids,
				tag: p.options.tag,
				sizer,
				signal,
				ready: () => p.quiet(() => {}),
				live: (frame) => {
					if (frame.kind === "held" || frame.kind === "released" || frame.kind === "retry")
						void p.tell({ ...frame, runId }).catch(() => {});
				},
			},
			{
				model,
				previous: history.summary?.text,
				runs: plan.summarize,
				elided,
				candidates: others.map((read) => read.text),
				summaryTokens: budget.summaryTokens,
				skills: loaded.flatMap((item) => item.skill ?? []),
			},
		),
	);
	for (const row of made.rows) {
		if (row.kind === "usage") await p.land({ ...row, runId });
		else {
			const { stepId: _stepId, ...skipped } = row;
			await p.land({ ...skipped, runId });
		}
	}
	if (made.end !== "done" || made.text === undefined) {
		if (made.spend !== undefined) await p.land({ ...spentRow(p, model.model, made.spend), runId });
		if (made.end === "stopped") return STOPPED;
		if (made.end === "threw") throw made.error;
		return made.end === "failed" ? endedAs(p, { kind: "notice", notice: made.notice }) : dropped();
	}

	const picks = [...new Set(made.restore)].flatMap((number) => others[number - 1] ?? []);
	const reads = [...pinned, ...picks];
	const summaryId = ids.newId();
	const { restored, left, failure } = await restoredReads(
		p,
		summaryId,
		reads,
		pinned.length,
		budget.restoreTokens ?? 0,
		visibleFilesOf(plan.keep, elided),
	);
	const named = left.map((read) => read.text).join("; ");
	const noteRoom = Math.floor(made.maxChars * OMITTED_SHARE);
	const kept = new Set(
		made.keep ?? fittingSkills(loaded, sizer.charsOf(Math.floor(budget.poolTokens * SKILLS_SHARE))),
	);
	const skills = loaded.flatMap(({ skill }) => skill ?? []);
	const [stay, gone] = [skills.filter((skill) => kept.has(skill)), skills.filter((skill) => !kept.has(skill))];
	// A skill that leaves is not named.
	const omitted =
		(left.length === 0 ? "" : `\n\n${headOf(notRestored({ reads: named }), noteRoom)}`) +
		(stay.length === 0
			? ""
			: `\n\n${headOf(skillsCurrent({ skills: stay.map((skill) => `\`${skill}\``).join(", ") }), noteRoom)}`);
	await p.land({
		kind: "summary",
		id: summaryId,
		runId,
		at: scheduler.nowMs(),
		text: capSummaryToBudget(made.text, Math.max(0, made.maxChars - omitted.length)) + omitted,
		covers,
		...head,
		...made.spend,
		...(gone.length === 0 ? {} : { dropped: gone }),
		restored,
		retired: keptThoughts(plan.keep),
	});
	if (gone.length > 0) p.fronts.drop(gone);
	// The summary is paid for; it stands.
	if (failure !== undefined) throw failure.error;
	return undefined;
}

/** The history the next step sends, after a rotation or a compaction when it outgrew its pool. */
export async function fittedHistory(
	p: RunPort,
	run: RunRoute,
	candidates: Candidates,
	tools: ReadonlyMap<string, Tool>,
	/** The system prompt, the tool list and the answer schema. */
	fixed: Measured,
	/** Whether to shed passing reminders at a cold point. */
	cold: boolean,
): Promise<Fitted> {
	const { runId, sizer } = p;
	const { thread, history } = await p.quiet(() => ({ thread: p.thread(), history: historyOf(p.thread(), cold) }));
	const { runs, covers, restored, summary } = history;
	const sized = run.sizing(candidates);
	// A window the top alone overflows sizes nothing; the request check leaves its route out.
	const [first, ...more] = sized.filter(({ view }) => sizer.fits(view, fixed));
	// No history fits where the top alone does not: end before paying to shrink it.
	if (first === undefined) return { ended: await endedAs(p, tooLong(candidates[0])) };
	const view = tightest([first, ...more]);
	const budget = budgetOf(view);
	const floatingChars = sizer.charsOf(floatingTokensOf(budget));
	const carried =
		(summary === undefined || summary.text.length === 0 ? 0 : historySummary({ summary: summary.text }).length) +
		historyChars(readTurns(restored)) +
		Math.max(0, fixed.chars - sizer.charsOf(fixedTokensOf(view))) +
		floatingChars;
	const plan = planRotation(runs, budget, sizer, runId, covers.elided, carried);
	const next = mergeCoverage(covers, plan, runs, runId);
	if (sameCoverage(covers, next)) return { history, floatingChars };
	if (plan.summarize.length > 0) {
		const over = await compact(p, thread, history, plan, next, budget, tools);
		if (over !== undefined) return { ended: over };
	} else {
		const { head } = history;
		await p.land({
			kind: "rotation",
			id: p.ids.newId(),
			runId,
			at: p.scheduler.nowMs(),
			covers: next,
			...(head === undefined ? {} : { after: head }),
		});
	}
	return { history: await p.quiet(() => historyOf(p.thread(), cold)), floatingChars };
}

/** What a model was sent up to the end of this run: the summary standing then, and the runs since. */
function historyThrough(thread: Thread, through: string): History {
	const last = placedEntries(thread).findLast((entry) => entryRun(entry) === through && !rulesOf(entry).trails);
	const above =
		last === undefined ? null : branchOf(thread, entryId(last) ?? "", { id: thread.id, now: thread.createdAt });
	if (above === null) throw new Error(`The record holds no row of run ${through}.`);
	return historyOf(above);
}

/** A summary of everything above this row's run, or why there is none. `rows` are to be stored either way. */
export async function summaryThrough(
	d: SummaryDeps,
	work: {
		thread: Thread;
		row: string;
		use: ModelUse;
		compactor: () => Promise<CompactionModel | null>;
	},
): Promise<
	{ rows: UsageEntry[] } & (
		| { ok: true; covers: string[]; text: string; spend: Spend }
		| { ok: false; error: unknown }
		| { ok: false; refusal: "nothing" | "noModel" | "stopped" | "failed"; notice?: Notice }
	)
> {
	const { thread, row, use } = work;
	const refuse = (refusal: "nothing" | "noModel" | "stopped") => ({ ok: false as const, refusal, rows: [] });
	const above = runsAbove(thread, row);
	const through = above?.at(-1);
	if (above === null || through === undefined) return refuse("nothing");
	const { runs, summary, covers } = historyThrough(thread, through);
	if (runs.length === 0 && summary === undefined) return refuse("nothing");
	const chosen = await ended(d.signal, work.compactor);
	if (chosen === undefined) return refuse("stopped");
	if ("error" in chosen) throw chosen.error;
	if (chosen.value === null) return refuse("noModel");
	const { model } = thread;
	const routed = model === undefined ? undefined : await ended(d.signal, () => d.engine.resolver.routes(model, use));
	if (routed !== undefined && "error" in routed) throw routed.error;
	const routes = routed?.value;
	const view = routes?.ok ? tightest(d.engine.lifecycle.begin().sizing(routes.candidates)) : undefined;

	const made = await summarized(d, {
		model: chosen.value,
		previous: summary?.text,
		runs,
		elided: new Set(covers.elided),
		candidates: [],
		summaryTokens: budgetOf(view).summaryTokens,
	});
	const rows = made.rows.flatMap((row): UsageEntry[] => {
		if (row.kind !== "usage") return [];
		const { runId: _runId, ...held } = row;
		return [held];
	});
	if (made.end === "done" && made.text !== undefined)
		return {
			ok: true,
			covers: above,
			text: capSummaryToBudget(made.text, made.maxChars),
			spend: made.spend ?? {},
			rows,
		};
	if (made.spend !== undefined) rows.push(spentRow(d, chosen.value.model, made.spend));
	if (made.end === "threw") return { ok: false, error: made.error, rows };
	if (d.signal.aborted || made.end === "stopped") return { ok: false, refusal: "stopped", rows };
	return { ok: false, refusal: "failed", ...(made.end === "failed" ? { notice: made.notice } : {}), rows };
}
