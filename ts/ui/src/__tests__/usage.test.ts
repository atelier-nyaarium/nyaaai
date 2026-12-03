import { expect } from "bun:test";
import { usageView } from "@nyaaai/agentic/usage/view";
import type { SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import type { UsageRecord } from "@nyaaai/contract/shapes/usage";
import { pageTests } from "./browser";

////////////////////////////////
//  Helpers

const SNAPSHOT: SettingsSnapshot = {
	providers: [],
	kinds: [],
	models: null,
	records: {},
	zdrOnly: true,
	test: null,
};

const LUNA = "openrouter:gpt-6-luna";
const HAIKU = "openrouter:claude-haiku";
const BOX = "local:box/llama";
const TEAM = { entry: "team", label: "Team Go" };
const APP = "~/projects/demo/";
const MORNING = new Date().setHours(8, 7, 8, 0);

const LABELS: Readonly<Record<string, string>> = {
	[LUNA]: "GPT-6 Luna",
	[HAIKU]: "Claude Haiku 5.5",
	[BOX]: "Llama Box",
};

const name = (model: string) => ({ key: model, display: model, label: LABELS[model] ?? model });

const RECORDS: UsageRecord[] = [
	{
		id: "u1",
		at: MORNING + 9_000,
		feature: "chat",
		lane: "ghost",
		model: LUNA,
		...TEAM,
		app: APP,
		ms: 1_400,
		in: 3_912,
		out: 41,
		cost: 0.0004,
		provider: "Azure",
		finish: "stop",
		stats: { latencyMs: 1_300, generationMs: 1_100, provider: "Azure" },
	},
	{
		id: "u2",
		at: MORNING + 4_000,
		feature: "chat",
		lane: "steps",
		model: LUNA,
		...TEAM,
		app: APP,
		ms: 20_000,
		cost: 0,
		failure: "timedOut",
	},
	{
		id: "u3",
		at: MORNING,
		feature: "chat",
		lane: "primer",
		model: LUNA,
		...TEAM,
		app: APP,
		ms: 1_600,
		in: 8_207,
		out: 133,
		cost: 0.0009,
		provider: "OpenAI",
		finish: "stop",
	},
	{
		id: "u4",
		at: MORNING - 60_000,
		feature: "chat",
		lane: "ghost",
		model: HAIKU,
		app: APP,
		ms: 2_100,
		in: 3_800,
		out: 30,
		cost: 0.0007,
		provider: "Google",
		finish: "stop",
	},
	{
		id: "u6",
		at: MORNING - 75_000,
		feature: "chat",
		lane: "ghost",
		model: BOX,
		entry: "box",
		label: "Box",
		app: APP,
		ms: 900,
		in: 3_700,
		out: 28,
		cost: 0,
		unpriced: true,
		finish: "stop",
	},
	{
		id: "u5",
		at: MORNING - 90_000,
		feature: "chat",
		model: LUNA,
		app: APP,
		first: 900,
		ms: 5_200,
		in: 12_000,
		out: 400,
		cost: 0.003,
		provider: "Azure",
		finish: "stop",
	},
];

const { open, test } = await pageTests("usagePage.tsx");

////////////////////////////////
//  Tests

test("a model's requests open and filter, and the page fits", async () => {
	let hold: Promise<void> | undefined;
	const { page, asked } = await open(SNAPSHOT, {
		usage: async (request) => {
			await hold;
			return { usage: usageView(RECORDS, request.ask, name) };
		},
	});
	const row = page.getByRole("row").filter({ hasText: "Team Go" }).first();
	await row.waitFor();
	const { promise, resolve } = Promise.withResolvers<void>();
	hold = promise;
	await row.click();
	await asked(2);
	// The table stays while it loads.
	expect(await row.isVisible()).toBe(true);
	resolve();
	await page.getByRole("cell", { name: "3,912" }).waitFor();
	const overflow = await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
	const localCost = await page
		.getByRole("row")
		.filter({ hasText: "Llama Box" })
		.getByRole("cell")
		.nth(2)
		.textContent();
	await page.getByRole("checkbox", { name: "Failures only" }).check();
	await page.getByRole("cell", { name: "timed out", exact: true }).waitFor();
	expect({ overflow, localCost, asks: await asked(3) }).toEqual({
		overflow: true,
		localCost: "",
		asks: [
			{ type: "usage", ask: { feature: "chat", model: null, entry: null, failures: false } },
			{ type: "usage", ask: { feature: "chat", model: LUNA, entry: "team", failures: false } },
			{ type: "usage", ask: { feature: "chat", model: LUNA, entry: "team", failures: true } },
		],
	});
});

test("a feature no label names shows its id", async () => {
	const records = ["unlabelled", "constructor", "__proto__"].map(
		(feature, at): UsageRecord => ({ ...(RECORDS[0] as UsageRecord), id: `f${at}`, feature }),
	);
	const { page, asked } = await open(SNAPSHOT, {
		usage: (request) => ({ usage: usageView(records, request.ask, name) }),
	});
	await asked(2);
	expect({
		checked: await page.getByRole("radio", { name: "unlabelled" }).isChecked(),
		builtIns: [
			await page.getByRole("radio", { name: "constructor" }).count(),
			await page.getByRole("radio", { name: "__proto__" }).count(),
		],
	}).toEqual({ checked: true, builtIns: [1, 1] });
});

test("a tab the view does not list falls back to one with requests", async () => {
	const { page, asked } = await open(SNAPSHOT, {
		usage: (request) => {
			const view = usageView(RECORDS, request.ask, name);
			const features =
				request.ask.feature === "analysis"
					? view.features.filter((each) => each.feature !== "analysis")
					: view.features;
			return { usage: { ...view, features } };
		},
	});
	await page.getByRole("radio", { name: "Analysis" }).locator("..").click();
	await asked(3);
	expect({
		checked: await page.getByRole("radio", { name: "Chat" }).isChecked(),
		asks: await asked(3),
	}).toEqual({
		checked: true,
		asks: [
			{ type: "usage", ask: { feature: "chat", model: null, entry: null, failures: false } },
			{ type: "usage", ask: { feature: "analysis", model: null, entry: null, failures: false } },
			{ type: "usage", ask: { feature: "chat", model: null, entry: null, failures: false } },
		],
	});
});

test("a failed read offers Retry, which asks again", async () => {
	const { page, answers, asked } = await open(SNAPSHOT, {
		usage: () => {
			throw new Error("unreadable");
		},
	});
	await page.getByRole("button", { name: "Retry" }).waitFor();
	const before = [...(await asked(1))];
	answers.usage = (request) => ({ usage: usageView(RECORDS, request.ask, name) });
	await page.getByRole("button", { name: "Retry" }).click();
	await page.getByRole("row").filter({ hasText: "Llama Box" }).waitFor();
	expect(await asked(2)).toEqual([
		...before,
		{ type: "usage", ask: { feature: "chat", model: null, entry: null, failures: false } },
	]);
});
