// What a model browser shows of the listed models.

import { fixedText } from "@nyaaai/contract/number";
import type { BrowseDetail, BrowseModel, ProviderRow, TestRecord } from "@nyaaai/contract/shapes/model";
import type {
	Check,
	RecordView,
	RefusalCode,
	TableRow,
	TestOutcome,
	TestVerdict,
	TestView,
} from "@nyaaai/contract/shapes/settings";
import type { ApiFamily } from "@nyaaai/contract/shapes/step";
import { asciiLower, trimText } from "@nyaaai/contract/text";
import { costText, tokensText, usd } from "../usage/text";
import type { StateText } from "./providerRows";
import { refusalText, statusText } from "./text";

////////////////////////////////
//  Interfaces & Types

export interface ModelSearch {
	query: string;
	/** Only models that take tools. */
	tools: boolean;
}

export interface ModelFact {
	label: string;
	text: string;
	/** `YYYY-MM-DD`, after the text. */
	date?: string;
}

export interface RecordLine {
	check: Check;
	label: string;
	verdict: TestRecord["checks"]["schema"];
	/** Blank when the verdict says it. */
	note: string;
}

/** With no verdict it runs or waits. */
export type CheckLine = Omit<RecordLine, "verdict"> & Partial<Pick<RecordLine, "verdict">>;

export interface TestCard {
	lines: CheckLine[];
	/** How it ended, unless by an error. */
	state?: StateText;
	/** The cost, unless free. */
	spent?: string;
}

/** USD per million tokens. */
export interface RowPrices {
	prompt: string;
	completion: string;
}

export interface TestOffer {
	/** What the action says. */
	text: string;
	free: boolean;
	/** No other test runs. */
	ready: boolean;
	/** The cost, or the test that runs. */
	note?: StateText;
}

export interface ModelAction {
	/** The verdict, or why no test. */
	state?: StateText;
	/** The record's cost, unless free. */
	spent?: string;
	/** It can be added with no test. */
	add: boolean;
	test?: TestOffer;
}

////////////////////////////////
//  Constants

const DOT = " \u{b7} ";

const ARROW = " \u{2192} ";

/** In the order a test runs them. */
export const CHECKS: readonly Check[] = ["toolPlus", "recovery", "reasoning", "schema", "cache"];

export const CHECK_TEXTS: Readonly<Record<Check, string>> = {
	toolPlus: "Tool+",
	recovery: "Bad-argument recovery",
	reasoning: "Reasoning passed back",
	schema: "Schema",
	cache: "Cache",
};

const API_TEXTS: Readonly<Record<ApiFamily, string>> = {
	"chat-completions": "Chat Completions",
	responses: "Responses",
	messages: "Messages",
	"generate-content": "generateContent",
};

const CACHE_TEXTS: Readonly<Record<NonNullable<BrowseDetail["cache"]>, string>> = {
	implicit: "Implicit",
	explicit: "Explicit",
};

/** Parameters the library sends. */
export const SENT_PARAMETERS: readonly string[] = ["tools", "structured_outputs", "structured_output", "reasoning"];

/** An upper estimate of one test's tokens. */
const TEST_TOKENS = { prompt: 240_000, completion: 55_000 };

////////////////////////////////
//  Functions & Helpers

/** Matches the label and the display id. */
export function searchModels(models: readonly BrowseModel[], search: ModelSearch): BrowseModel[] {
	const needle = asciiLower(trimText(search.query));
	return models.filter(
		({ tools, label, display }) =>
			(!search.tools || tools === "ok") &&
			(asciiLower(label).includes(needle) || asciiLower(display).includes(needle)),
	);
}

/** A row's one word; blank when untested. */
export function modelTag(
	model: Pick<BrowseModel, "curated">,
	record: RecordView | undefined,
	testing: boolean,
): string {
	if (testing) return "testing";
	if (model.curated) return "curated";
	if (record === undefined) return "";
	if (record.added) return "added";
	return record.verdict.kind === "passed" ? "tested" : "tested, failed";
}

/** A row's price and context. */
export function rowFacts({ price, context }: Pick<BrowseModel, "price" | "context">): string {
	const facts: string[] = [];
	if (typeof price === "object")
		facts.push(isFree(price) ? "free" : `${usd(price.prompt[0])} / ${usd(price.completion[0])}`);
	if (context !== undefined) facts.push(tokensText(context));
	return facts.join(DOT);
}

/** The model's facts, then its detail's. */
export function modelFacts(model: BrowseModel, detail: BrowseDetail | null): ModelFact[] {
	const { price, context, inputs, outputs, family } = model;
	const facts: ModelFact[] = [];
	const add = (label: string, text: string | undefined) => {
		if (text !== undefined && text !== "") facts.push({ label, text });
	};
	add("Context", context === undefined ? undefined : tokensText(context));
	if (typeof price === "object") {
		add("In $/M", rangeText(price.prompt, " to "));
		add("Out $/M", rangeText(price.completion, " to "));
	}
	if (inputs.length > 0) add("Modality", `${inputs.join(" + ")}${ARROW}${outputs.join(" + ")}`);
	add("API", family === undefined ? undefined : API_TEXTS[family]);
	if (detail === null) return facts;
	const { maxOutput, efforts, choice, cache, retention } = detail;
	add("Max out", maxOutput === undefined ? undefined : tokensText(maxOutput));
	add("Efforts", efforts?.join(", "));
	add("Tool choice", choice?.join(", "));
	add("Cache", cache === undefined ? undefined : CACHE_TEXTS[cache]);
	if (retention?.zdr === false) add("ZDR", "No");
	else if (retention?.until !== undefined) facts.push({ label: "ZDR", text: "Until", date: retention.until });
	else if (retention !== undefined) add("ZDR", "Yes");
	return facts;
}

/** Zero-retention hosts first. */
export function modelHosts(hosts: readonly ProviderRow[]): ProviderRow[] {
	return [...hosts.filter((host) => host.zdr), ...hosts.filter((host) => !host.zdr)];
}

export function recordLines({ checks, cache }: Pick<RecordView, "checks" | "cache">): RecordLine[] {
	return CHECKS.map((check) => {
		const label = CHECK_TEXTS[check];
		if (check === "cache") return { check, label, verdict: cache === "none" ? "n/a" : "pass", note: cache };
		const verdict = checks[check];
		return { check, label, verdict, note: verdict === "n/a" ? verdict : "" };
	});
}

/** Why a model cannot be tested, judged before its key. */
export function testBlock(
	model: Pick<BrowseModel, "curated" | "tools" | "retestable">,
	verdict: TestVerdict | undefined,
): RefusalCode | null {
	const final = verdict !== undefined && (model.retestable !== true || verdict.kind === "passed");
	if (model.curated || final) return "untestable";
	if (model.tools === "none") return "noTools";
	return model.tools === "noZdrHost" ? "noZdrHost" : null;
}

/** What a person can do with a model; `running` is the label a test runs for. */
export function modelAction(model: BrowseModel, record: RecordView | undefined, running?: string): ModelAction {
	if (model.curated) return { state: { text: "Curated" }, add: false };
	const blocked = testBlock(model, record?.verdict);
	const free = isFree(model.price);
	const test: TestOffer = {
		text: free ? "Test and Add" : "$ Test and Add",
		free,
		ready: running === undefined,
	};
	if (record !== undefined)
		return {
			state: recordState(record),
			...(model.price === "free" ? {} : { spent: costText(record.cost, record.estimated) }),
			add: record.verdict.kind === "passed" && !record.added,
			...(blocked === null ? { test } : {}),
		};
	if (blocked !== null) {
		const text = blocked === "noZdrHost" ? "No zero-retention host takes tools." : refusalText(blocked);
		return { state: { text }, add: false };
	}
	const note = running === undefined ? costNote(model.price) : { text: `Testing ${running}` };
	return { add: false, test: { ...test, ...(note === undefined ? {} : { note }) } };
}

/** What a running or ended test says; `provider` is its label. */
export function testCard(test: TestView, provider?: string): TestCard {
	const { checks, spent, estimated, free, outcome } = test;
	const lines = CHECKS.map((check): CheckLine => {
		const { verdict, done, passed } = checks[check];
		const label = CHECK_TEXTS[check];
		const count = `${passed}/${done}`;
		if (verdict === undefined) return { check, label, note: done === 0 ? "" : count };
		return { check, label, verdict, note: verdict === "n/a" ? verdict : count };
	});
	const state = outcome === undefined ? undefined : outcomeState(outcome, provider);
	const cost = costText(spent, estimated);
	return {
		lines,
		...(state === undefined ? {} : { state }),
		...(free === true ? {} : { spent: outcome === undefined ? `${cost} so far` : cost }),
	};
}

/** A table row's prices; blank when unknown. */
export function rowPrices({ prompt, completion }: Pick<TableRow, "prompt" | "completion">): RowPrices {
	if (prompt !== undefined && completion !== undefined && isFree({ prompt, completion }))
		return { prompt: "free", completion: "free" };
	return {
		prompt: prompt === undefined ? "" : rangeText(prompt, "-"),
		completion: completion === undefined ? "" : rangeText(completion, "-"),
	};
}

function outcomeState(outcome: TestOutcome, provider: string | undefined): StateText | undefined {
	switch (outcome.kind) {
		case "tested":
			return recordState({ verdict: outcome.verdict, added: true });
		case "cancelled":
			return { text: "Cancelled" };
		case "unavailable":
			return { tone: "bad", text: statusText(outcome) };
		case "refused":
			return { tone: "bad", text: refusalText(outcome.code, provider === undefined ? {} : { provider }) };
		case "error":
			return outcome.reason === undefined ? undefined : { tone: "bad", text: outcome.reason };
	}
}

function recordState({ verdict, added }: Pick<RecordView, "verdict" | "added">): StateText {
	if (verdict.kind === "failed") return { tone: "bad", text: `Not added: ${CHECK_TEXTS[verdict.gate]} failed` };
	return { tone: "ok", text: added ? "Added" : "Passed" };
}

/** A free kind needs no note. */
function costNote(price: BrowseModel["price"]): StateText | undefined {
	if (price === "free") return undefined;
	if (price === "unknown") return { tone: "warn", text: "Testing will cost an unknown amount" };
	if (isFree(price)) return { text: "Testing is free" };
	const cost = (TEST_TOKENS.prompt * price.prompt[1] + TEST_TOKENS.completion * price.completion[1]) / 1_000_000;
	return { tone: "warn", text: `Testing will cost ${cost < 0.005 ? "less than $0.01" : `about ${usd(cost)}`}` };
}

function isFree(price: BrowseModel["price"]): boolean {
	if (typeof price !== "object") return price === "free";
	return [...price.prompt, ...price.completion].every((each) => each === 0);
}

function rangeText([low, high]: readonly [number, number], between: string): string {
	return low === high ? fixedText(low, 2) : `${fixedText(low, 2)}${between}${fixedText(high, 2)}`;
}
