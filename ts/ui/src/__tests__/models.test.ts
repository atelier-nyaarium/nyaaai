import { expect } from "bun:test";
import type { SettingsSnapshot, TableRow } from "@nyaaai/contract/shapes/settings";
import { pageTests } from "./browser";

////////////////////////////////
//  Helpers

const VIA = { entry: "main", label: "Main" };

function row(label: string, more: Partial<TableRow> = {}): TableRow {
	return {
		key: label,
		display: label,
		label,
		shown: true,
		status: "ok",
		tools: true,
		schema: true,
		reasoning: false,
		cache: "none",
		...more,
	};
}

const option = (key: string) => ({ key, label: key, via: VIA, facts: "", efforts: ["low" as const, "high" as const] });

const SNAPSHOT: SettingsSnapshot = {
	providers: [],
	kinds: [],
	models: {
		uses: [
			{ use: "chat", options: [option("Alder"), option("Birch")], pick: { picked: "Alder", marked: false } },
			{ use: "compaction", options: [option("Alder")], pick: { marked: true } },
		],
		table: [
			{
				label: "Hosted",
				rows: [
					row("Birch", { via: VIA, context: 200_000, prompt: [2, 3], completion: [4, 4] }),
					row("Cedar", { addedBy: "main" }),
					row("Alder", { via: VIA, context: 1_000_000, prompt: [0, 0], completion: [0, 0] }),
				],
			},
			{ entry: "box", label: "Box", rows: [row("Aspen"), row("Beech", { context: 8_000 })] },
		],
	},
	records: {},
	zdrOnly: true,
	test: null,
};

const { open, test } = await pageTests("modelsPage.tsx");

async function opened() {
	const held = await open(SNAPSHOT);
	await held.page.getByRole("table").waitFor();
	return held;
}

test("a model and an effort are picked, also after the picked model is gone", async () => {
	const { page, asked } = await opened();
	await page.getByLabel("Talk model").selectOption("Birch");
	await page.getByLabel("Talk effort").selectOption("high");
	const gone = page.getByLabel("Summary model");
	expect(await gone.inputValue()).toBe("");
	await gone.selectOption("Alder");
	expect(await asked(3)).toEqual([
		{ type: "pick", use: "chat", model: "Birch" },
		{ type: "effort", use: "chat", effort: "high" },
		{ type: "pick", use: "compaction", model: "Alder" },
	]);
});

test("a refused change goes back", async () => {
	const { page, answers } = await opened();
	answers.pick = () => "notOffered";
	const pick = page.getByLabel("Talk model");
	await pick.selectOption("Birch");
	await page.getByRole("alert").waitFor();
	expect(await pick.inputValue()).toBe("Alder");
	answers.showModel = () => "notInTable";
	answers.zdrOnly = () => "changed";
	const boxes = page.getByRole("checkbox");
	for (const box of [boxes.first(), boxes.last()]) {
		const before = (await page.getByRole("alert").textContent()) ?? "";
		const next = page.getByRole("alert").filter({ hasNotText: before });
		await box.click();
		await next.waitFor();
		expect(await box.isChecked()).toBe(true);
	}
});

test("the table hides and removes models", async () => {
	const { page, asked } = await opened();
	await page.getByRole("checkbox", { name: "Birch" }).uncheck();
	const remove = page.getByRole("button", { name: "Remove" });
	expect(await remove.count()).toBe(1);
	await remove.click();
	expect(await asked(2)).toEqual([
		{ type: "showModel", model: "Birch", shown: false },
		{ type: "removeModel", entry: "main", model: "Cedar" },
	]);
});

test("a header sorts each group both ways, missing values last", async () => {
	const { page } = await opened();
	const names = () => page.getByRole("row").locator("td:nth-child(2)").allTextContents();
	const header = page.getByRole("columnheader", { name: "Context" });
	await header.click();
	expect(await names()).toEqual(["Birch", "Alder", "Cedar", "Beech", "Aspen"]);
	await header.press("Enter");
	expect(await names()).toEqual(["Alder", "Birch", "Cedar", "Beech", "Aspen"]);
});

test("on a narrow page the table scrolls and keeps each model's name in view", async () => {
	const { page } = await opened();
	await page.setViewportSize({ width: 480, height: 800 });
	await page.getByRole("columnheader", { name: "Cache" }).scrollIntoViewIfNeeded();
	const name = await page.getByRole("cell", { name: "Birch", exact: true }).boundingBox();
	const cache = await page.getByRole("columnheader", { name: "Cache" }).boundingBox();
	expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(480);
	expect(name?.x).toBeGreaterThanOrEqual(0);
	expect((cache?.x ?? 480) + (cache?.width ?? 0)).toBeLessThanOrEqual(480);
});
