import { expect } from "bun:test";
import type { BrowseModel } from "@nyaaai/contract/shapes/model";
import type { ProviderView } from "@nyaaai/contract/shapes/provider";
import type { RecordView, SettingsSnapshot, TestView } from "@nyaaai/contract/shapes/settings";
import { pageTests } from "./browser";

////////////////////////////////
//  Helpers

const MAIN: ProviderView = { id: "main", kind: "openrouter", label: "Main", status: { kind: "ok" } };

const LAB: ProviderView = { id: "lab", kind: "compatible", label: "Lab", status: { kind: "ok" } };

const SNAPSHOT: SettingsSnapshot = {
	providers: [MAIN, LAB],
	kinds: [
		{ kind: "openrouter", label: "OpenRouter", field: "key" },
		{ kind: "compatible", label: "OpenAI-compatible", field: "url" },
	],
	models: null,
	records: {},
	zdrOnly: true,
	test: null,
};

function model(id: string, more: Partial<BrowseModel> = {}): BrowseModel {
	return {
		id,
		display: id,
		label: id,
		curated: false,
		description: "",
		inputs: [],
		outputs: [],
		parameters: [],
		price: "unknown",
		tools: "ok",
		retestable: true,
		...more,
	};
}

const MODELS = { main: [model("Alder"), model("Birch", { tools: "none" })], lab: [model("Cedar")] };

const ZERO = { done: 0, passed: 0 };

const TEST: TestView = {
	entry: "lab",
	model: "Cedar",
	label: "Cedar",
	checks: { toolPlus: ZERO, recovery: ZERO, reasoning: ZERO, schema: ZERO, cache: ZERO },
	current: "toolPlus",
	spent: 0.25,
	estimated: false,
};

const RECORD: RecordView = {
	checks: { toolPlus: "pass", recovery: "pass", reasoning: "n/a", schema: "pass" },
	cache: "implicit",
	cost: 0.25,
	date: "2026-01-02",
	verdict: { kind: "passed" },
	added: false,
	estimated: false,
};

const { open, test } = await pageTests("modelsPage.tsx");

async function opened(snapshot = SNAPSHOT) {
	const held = await open(snapshot);
	const { page, answers } = held;
	answers.browse = ({ entry }) => ({ entry: entry ?? "", models: MODELS[entry as "main" | "lab"] });
	answers.detail = () => ({ detail: {} });
	const button = (name: string) => page.getByRole("button", { name });
	const ran = async (count: number) => (await held.asked(count)).filter((each) => !isRead(each));
	return { ...held, button, ran };
}

const isRead = (asked: unknown) => ["browse", "detail"].includes((asked as { type: string }).type);

test("the browser lists the chosen provider's models, and asks again after a refusal", async () => {
	const { page, answers, button, show } = await opened({ ...SNAPSHOT, providers: [] });
	expect(await button("Browse models").isDisabled()).toBe(true);
	show({ ...SNAPSHOT, providers: [MAIN] });
	await button("Browse models").click();
	await button("Alder").waitFor();
	expect(await page.getByLabel("Provider").count()).toBe(0);
	show(SNAPSHOT);
	const { browse } = answers;
	answers.browse = () => "unreachable";
	await page.getByLabel("Provider").selectOption("lab");
	await button("Retry").waitFor();
	if (browse !== undefined) answers.browse = browse;
	await button("Retry").click();
	await button("Cedar").waitFor();
	expect(await button("Alder").count()).toBe(0);
});

test("a search and the tools switch narrow the list", async () => {
	const { page, button } = await opened();
	await button("Browse models").click();
	await button("Alder").waitFor();
	expect(await button("Birch").count()).toBe(0);
	await page.getByRole("checkbox", { name: "Tools" }).uncheck();
	await page.getByLabel("Search models").fill("bir");
	await button("Birch").waitFor();
	expect(await button("Alder").count()).toBe(0);
});

test("a model is tested, cancelled, tested again and added", async () => {
	const { page, button, ran, show } = await opened();
	await button("Browse models").click();
	await page.getByLabel("Provider").selectOption("lab");
	await button("Cedar").click();
	await button("Test and Add").click();
	show({ ...SNAPSHOT, test: TEST });
	await button("Cancel").click();
	show({ ...SNAPSHOT, test: { ...TEST, outcome: { kind: "cancelled" } } });
	await button("Dismiss").click();
	const failed: RecordView = { ...RECORD, verdict: { kind: "failed", gate: "toolPlus" } };
	show({ ...SNAPSHOT, records: { lab: { Cedar: failed } } });
	await button("Test and Add").click();
	show({ ...SNAPSHOT, records: { lab: { Cedar: RECORD } } });
	await page.getByRole("button", { name: "Add", exact: true }).click();
	const lab = { entry: "lab", model: "Cedar" };
	expect(await ran(8)).toEqual([
		{ type: "test", ...lab },
		{ type: "cancelTest" },
		{ type: "clearTest" },
		{ type: "test", ...lab },
		{ type: "addModel", ...lab },
	]);
});

test("the page names the running test, and opens the browser at it", async () => {
	const { page, button, show } = await opened({ ...SNAPSHOT, test: TEST });
	await page.getByText("Testing Cedar").waitFor();
	await button("Browse models").click();
	await button("Cancel").waitFor();
	await button("Settings").click();
	show({ ...SNAPSHOT, providers: [], test: TEST });
	await page.getByText("Testing Cedar").waitFor();
});
