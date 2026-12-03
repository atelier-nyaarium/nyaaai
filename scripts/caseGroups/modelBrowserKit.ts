// Model browser kinds of the browse group.

import { EntryRegistry } from "@nyaaai/agentic/provider/incarnation";
import type { Browser } from "@nyaaai/agentic/provider/kind";
import {
	modelAction,
	modelFacts,
	modelHosts,
	modelTag,
	recordLines,
	rowFacts,
	rowPrices,
	searchModels,
	testCard,
} from "@nyaaai/agentic/settings/browser";
import { ModelDetails } from "@nyaaai/agentic/settings/modelDetails";
import { z } from "@nyaaai/contract/shape";
import { BrowseDetail, BrowseModel, TestRecord } from "@nyaaai/contract/shapes/model";
import { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import { TableRow, TestView } from "@nyaaai/contract/shapes/settings";
import { kind } from "@nyaaai/testkit/caseGroup";
import { scriptedEntryKeys, scriptedProviderList } from "@nyaaai/testkit/scriptedPorts";

////////////////////////////////
//  Shapes

const BrowserRecord = z.object({
	verdict: z.discriminatedUnion("kind", [
		z.object({ kind: z.literal("passed") }),
		z.object({ kind: z.literal("failed"), gate: z.enum(["toolPlus", "recovery", "reasoning"]) }),
	]),
	added: z.boolean(),
	checks: TestRecord.shape.checks,
	cache: z.enum(["implicit", "explicit", "none"]),
	cost: z.number(),
	estimated: z.boolean(),
	date: z.string(),
});

const BrowserState = z.object({
	tone: z.enum(["ok", "warn", "bad"]).exactOptional(),
	text: z.string().exactOptional(),
});

const BrowserAction = z.object({
	state: BrowserState.exactOptional(),
	spent: z.string().exactOptional(),
	add: z.boolean(),
	test: z
		.object({ text: z.string(), free: z.boolean(), ready: z.boolean(), note: BrowserState.exactOptional() })
		.exactOptional(),
});

export const modelBrowserShapes = { BrowserRecord, BrowserState, BrowserAction };

////////////////////////////////
//  Kinds

export const modelBrowserKinds = {
	/** The row keys each search leaves. */
	modelSearch: kind(
		z.object({
			models: z.array(BrowseModel),
			searches: z.array(z.object({ query: z.string(), tools: z.boolean() })),
		}),
		z.object({ found: z.array(z.array(z.string())) }),
		({ models, searches }) => ({
			found: searches.map((search) => searchModels(models, search).map(({ id }) => id)),
		}),
	),
	/** One model's row, facts, record and action. */
	modelCard: kind(
		z.object({
			model: BrowseModel,
			detail: BrowseDetail.nullable(),
			record: BrowserRecord.exactOptional(),
			/** This model's test runs. */
			testing: z.boolean(),
			/** The label another test runs for. */
			running: z.string().exactOptional(),
		}),
		z.object({
			tag: z.string(),
			row: z.string(),
			facts: z.array(z.object({ label: z.string(), text: z.string(), date: z.string().exactOptional() })),
			hosts: z.array(z.string()),
			lines: z.array(
				z.object({
					check: z.string(),
					label: z.string(),
					verdict: z.enum(["pass", "fail", "n/a"]),
					note: z.string(),
				}),
			),
			action: BrowserAction,
		}),
		({ model, detail, record, testing, running }) => ({
			tag: modelTag(model, record, testing),
			row: rowFacts(model),
			facts: modelFacts(model, detail),
			hosts: modelHosts(detail?.hosts ?? []).map(({ name }) => name),
			lines: record === undefined ? [] : recordLines(record),
			action: modelAction(model, record, running),
		}),
	),
	/** A running or ended test. */
	testCard: kind(
		z.object({
			test: TestView,
			/** The provider's label. */
			provider: z.string().exactOptional(),
		}),
		z.object({
			lines: z.array(
				z.object({
					check: z.string(),
					label: z.string(),
					verdict: z.enum(["pass", "fail", "n/a"]).exactOptional(),
					note: z.string(),
				}),
			),
			state: BrowserState.exactOptional(),
			spent: z.string().exactOptional(),
		}),
		({ test, provider }) => testCard(test, provider),
	),
	rowPrices: kind(
		z.object({ rows: z.array(TableRow.pick({ prompt: true, completion: true })) }),
		z.object({ prices: z.array(z.object({ prompt: z.string(), completion: z.string() })) }),
		({ rows }) => ({ prices: rows.map(rowPrices) }),
	),
	/** Each read is of the entry as listed then. */
	modelDetails: kind(
		z.object({
			entries: z.array(ProviderEntry),
			/** What every browser lists. */
			models: z.array(BrowseModel),
			steps: z.array(
				z.discriminatedUnion("kind", [
					z.object({ kind: z.literal("list"), entries: z.array(ProviderEntry) }),
					z.object({ kind: z.literal("rekey"), entry: z.string() }),
					z.object({
						kind: z.literal("read"),
						entry: z.string(),
						key: z.string(),
						/** Null: the request fails. */
						detail: BrowseDetail.nullable(),
						/** The list once the request is out. */
						meanwhile: z.array(ProviderEntry).exactOptional(),
					}),
				]),
			),
		}),
		z.object({
			reads: z.array(
				z.object({
					answer: z.enum(["shown", "failed", "gone"]),
					detail: BrowseDetail.exactOptional(),
					/** The model id asked for. */
					asked: z.string().exactOptional(),
				}),
			),
		}),
		async ({ entries, models, steps }) => {
			const list = scriptedProviderList(entries);
			const keys = scriptedEntryKeys();
			const registry = new EntryRegistry({ list, keys });
			const details = new ModelDetails();
			const reads: Array<{ answer: "shown" | "failed" | "gone"; detail?: BrowseDetail; asked?: string }> = [];
			for (const step of steps) {
				if (step.kind === "list") {
					list.set(step.entries);
					continue;
				}
				if (step.kind === "rekey") {
					keys.set(step.entry, { kind: "none" });
					continue;
				}
				const incarnation = registry.incarnation(step.entry);
				if (incarnation === undefined) throw new Error(`No entry ${step.entry}.`);
				let asked: string | undefined;
				const browser: Browser = {
					list: async () => models,
					detail: async (id) => {
						asked = id;
						if (step.meanwhile !== undefined) list.set(step.meanwhile);
						if (step.detail === null) throw new Error("Not read.");
						return step.detail;
					},
				};
				const detail = await details.read(incarnation, browser, step.key);
				reads.push({
					answer: detail === undefined ? "gone" : detail === null ? "failed" : "shown",
					...(detail === undefined || detail === null ? {} : { detail }),
					...(asked === undefined ? {} : { asked }),
				});
			}
			registry.dispose();
			return { reads };
		},
	),
};
