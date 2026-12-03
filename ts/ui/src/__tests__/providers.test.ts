import { expect } from "bun:test";
import type { KindLine, ProviderView } from "@nyaaai/contract/shapes/provider";
import type { RefusalCode, SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { pageTests } from "./browser";

////////////////////////////////
//  Helpers

const KINDS: KindLine[] = [
	{ kind: "openrouter", label: "OpenRouter", field: "key" },
	{ kind: "opencode", plan: "go", label: "OpenCode Go", field: "key" },
	{ kind: "ollama", label: "Ollama", field: "url", url: "http://127.0.0.1:11434" },
	{ kind: "compatible", label: "OpenAI-compatible", field: "url", optionalKey: true },
];

const MAIN: ProviderView = {
	id: "main",
	kind: "openrouter",
	label: "Main",
	status: { kind: "ok" },
	facts: "$4.12 used",
	balance: true,
};

const TEAM: ProviderView = {
	id: "team",
	kind: "opencode",
	plan: "go",
	label: "Team",
	status: { kind: "ok" },
	extraUsage: false,
};

const LAB: ProviderView = {
	id: "lab",
	kind: "compatible",
	label: "Lab",
	url: "https://lab.example.test/v1",
	status: { kind: "ok" },
};

const SNAPSHOT: SettingsSnapshot = {
	providers: [MAIN, TEAM, LAB],
	kinds: KINDS,
	models: null,
	records: {},
	zdrOnly: true,
	test: null,
};

const { open, test } = await pageTests("providersPage.tsx");

/** The page's rows, and the line that adds. */
async function opened() {
	const held = await open(SNAPSHOT);
	const { page } = held;
	const row = (label: string) => page.locator("[draggable]").filter({ hasText: label });
	const add = page.locator("form").filter({ has: page.getByRole("button", { name: "Add" }) });
	await row("Lab").waitFor();
	return { ...held, row, add: add.first(), first: add.last() };
}

/** An answer the test gives later. */
function later() {
	let give: (answer: RefusalCode | null) => void = () => {};
	const answer = new Promise<RefusalCode | null>((resolve) => {
		give = resolve;
	});
	return { answer: () => answer, give };
}

////////////////////////////////
//  Tests

test("a row's extra usage shows at once, and goes back with a notice when refused", async () => {
	const { page, row, answers, asked } = await opened();
	const extra = row("Team").getByRole("checkbox");
	const refusal = later();
	answers.extraUsage = refusal.answer;
	await extra.click();
	expect(await extra.isChecked()).toBe(true);
	refusal.give("changed");
	await page.getByRole("alert").waitFor();
	expect(await extra.isChecked()).toBe(false);
	await row("Main").getByRole("button", { name: "Balance" }).click();
	await page.getByRole("alert").waitFor({ state: "detached" });
	expect(await asked(2)).toEqual([
		{ type: "extraUsage", entry: "team", on: true },
		{ type: "balance", entry: "main" },
	]);
});

test("one row is removed at a time, after a second click", async () => {
	const { row, page, answers, asked, show } = await opened();
	await row("Main").getByRole("button", { name: "Remove" }).click();
	await page.keyboard.press("Escape");
	await row("Main").getByRole("button", { name: "Remove" }).click();
	await row("Lab").getByRole("button", { name: "Remove" }).click();
	expect(await page.getByRole("button", { name: "Cancel" }).count()).toBe(1);
	answers.removeProvider = () => "changed";
	await row("Lab").getByRole("button", { name: "Remove" }).click();
	await row("Lab").getByRole("alert").waitFor();
	delete answers.removeProvider;
	await row("Lab").getByRole("button", { name: "Remove" }).click();
	expect(await asked(2)).toEqual([
		{ type: "removeProvider", entry: "lab" },
		{ type: "removeProvider", entry: "lab" },
	]);
	show({ ...SNAPSHOT, providers: [MAIN, TEAM] });
	await row("Lab").waitFor({ state: "detached" });
});

test("a typed key leaves the page once sent, and again after a refusal", async () => {
	const { row, page, answers, asked } = await opened();
	const held = () =>
		page.evaluate(() => [
			document.body.innerHTML.includes("fake"),
			[...document.querySelectorAll("input")].some((input) => input.value.includes("fake")),
		]);
	const key = row("Lab").getByLabel("API key");
	const refusal = later();
	answers.editKey = refusal.answer;
	await row("Lab").getByRole("button", { name: "Edit key" }).click();
	expect([await key.getAttribute("type"), await key.inputValue()]).toEqual(["password", ""]);
	expect(await row("Lab").getAttribute("draggable")).toBe("false");
	await key.fill("sk-fake-1");
	await key.press("Enter");
	expect(await held()).toEqual([false, false]);
	refusal.give("rejected");
	await row("Lab").getByRole("alert").waitFor();
	delete answers.editKey;
	await key.fill("sk-fake-2");
	await row("Lab").getByRole("button", { name: "Save" }).click();
	await key.waitFor({ state: "detached" });
	expect(await held()).toEqual([false, false]);
	expect(await asked(2)).toEqual([
		{ type: "editKey", entry: "lab", secret: "sk-fake-1" },
		{ type: "editKey", entry: "lab", secret: "sk-fake-2" },
	]);
});

test("a URL edit starts from the saved one and gives the focus back", async () => {
	const { row, answers, asked } = await opened();
	const focused = () => link.evaluate((element) => element === document.activeElement);
	const link = row("Lab").getByRole("button", { name: "Edit URL" });
	const url = row("Lab").getByLabel("URL");
	await link.click();
	expect(await url.inputValue()).toBe("https://lab.example.test/v1");
	await url.fill("https://unsaved.example.test");
	await url.press("Escape");
	expect(await focused()).toBe(true);
	await link.click();
	answers.editUrl = () => "unreachable";
	await url.fill("https://new.example.test/v1");
	await url.press("Enter");
	await row("Lab").getByRole("alert").waitFor();
	expect(await url.inputValue()).toBe("https://new.example.test/v1");
	delete answers.editUrl;
	await url.press("Enter");
	await url.waitFor({ state: "detached" });
	expect(await focused()).toBe(true);
	expect(await asked(2)).toEqual([
		{ type: "editUrl", entry: "lab", url: "https://new.example.test/v1" },
		{ type: "editUrl", entry: "lab", url: "https://new.example.test/v1" },
	]);
});

test("a cancelled edit is cancelled at the host too", async () => {
	const { row, page, answers, asked } = await opened();
	const aborted = new Promise<void>((resolve) => {
		answers.editKey = (_request, signal) =>
			new Promise((answer) =>
				signal.addEventListener("abort", () => {
					resolve();
					answer(null);
				}),
			);
	});
	await row("Main").getByRole("button", { name: "Edit key" }).click();
	await row("Main").getByLabel("API key").fill("sk-fake");
	await page.keyboard.press("Enter");
	await asked(1);
	await row("Main").getByRole("button", { name: "Cancel" }).click();
	await aborted;
	expect(await row("Main").getByRole("button", { name: "Edit key" }).isVisible()).toBe(true);
});

test("the add line sends what its kind takes, keeps the label of a refused add, and clears the rest", async () => {
	const { add, answers, asked } = await opened();
	const label = add.getByLabel("Label");
	const key = add.getByLabel("API key");
	const button = add.getByRole("button", { name: "Add" });
	const checking = add.getByText("Checking");
	const typed = async () => [await label.inputValue(), await key.inputValue()];
	expect(await button.isEnabled()).toBe(false);

	const refusal = later();
	answers.addProvider = refusal.answer;
	await label.fill("Spare");
	await key.fill("sk-fake-1");
	await key.press("Enter");
	expect([await typed(), await button.isEnabled()]).toEqual([["Spare", ""], false]);
	refusal.give("rejected");
	const shown = add.getByText("Rejected");
	await shown.waitFor();
	expect(await typed()).toEqual(["Spare", ""]);
	await key.fill("sk-fake-2");
	expect(await shown.count()).toBe(0);
	delete answers.addProvider;
	await button.click();
	await asked(2);
	await checking.waitFor({ state: "detached" });
	expect(await typed()).toEqual(["", ""]);

	await add.getByLabel("Kind").selectOption({ label: "Ollama" });
	await label.fill("Box");
	await button.click();
	await asked(3);
	await checking.waitFor({ state: "detached" });
	await add.getByLabel("Kind").selectOption({ label: "OpenAI-compatible" });
	await label.fill("");
	expect(await button.isEnabled()).toBe(false);
	await add.getByLabel("URL").fill("https://host.example.test/v1");
	await key.fill("sk-fake-3");
	await button.click();
	expect(await asked(4)).toEqual([
		{ type: "addProvider", fields: { kind: "openrouter", label: "Spare", secret: "sk-fake-1" } },
		{ type: "addProvider", fields: { kind: "openrouter", label: "Spare", secret: "sk-fake-2" } },
		{ type: "addProvider", fields: { kind: "ollama", label: "Box" } },
		{
			type: "addProvider",
			fields: { kind: "compatible", label: "", url: "https://host.example.test/v1", secret: "sk-fake-3" },
		},
	]);
});

test("a drop reorders, onto the add line too; a refused one goes back", async () => {
	const { page, row, add, answers, asked } = await opened();
	const order = () => page.locator("[draggable]").allTextContents();
	const before = await order();
	answers.reorderProviders = () => "changed";
	await row("Main").dragTo(add);
	await page.getByRole("alert").waitFor();
	expect(await order()).toEqual(before);
	delete answers.reorderProviders;
	const box = await row("Team").boundingBox();
	await row("Main").dragTo(row("Team"), { targetPosition: { x: 40, y: (box?.height ?? 0) - 4 } });
	expect(await asked(2)).toEqual([
		{ type: "reorderProviders", entries: ["team", "lab", "main"] },
		{ type: "reorderProviders", entries: ["team", "main", "lab"] },
	]);
	expect(await order()).toEqual([before[1], before[0], before[2]] as string[]);
});

test("a chosen file is imported, and an export is saved", async () => {
	const { page, answers, asked, told } = await opened();
	let chosen: string | undefined;
	page.on("dialog", (dialog) => void (chosen === undefined ? dialog.dismiss() : dialog.accept(chosen)));
	answers.importProviders = () => "invalid";
	answers.exportProviders = () => ({ file: "exported" });
	await page.getByRole("button", { name: "Import" }).click();
	chosen = "imported";
	await page.getByRole("button", { name: "Import" }).click();
	await page.getByRole("alert").waitFor();
	await page.getByRole("button", { name: "Export" }).click();
	await page.getByRole("alert").waitFor({ state: "detached" });
	expect(await asked(2)).toEqual([{ type: "importProviders", file: "imported" }, { type: "exportProviders" }]);
	expect(told).toEqual([{ saved: "exported" }]);
});

test("a first provider tells when it is checked, then shows its state", async () => {
	const { first, answers, told, show } = await opened();
	const added = later();
	answers.addProvider = added.answer;
	await first.getByLabel("API key").fill("sk-fake");
	await first.getByLabel("API key").press("Enter");
	await first.getByText("Checking").waitFor();
	const state = { kind: "foreign", for: "host.example.test" } as const;
	show({ ...SNAPSHOT, providers: [...SNAPSHOT.providers, { ...MAIN, id: "new", status: state }] });
	added.give(null);
	await first.getByText("host.example.test").waitFor();
	expect(told).toEqual([{ checking: true }, { checking: false }]);
});
