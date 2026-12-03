// A settings page's host over an engine.

import {
	addModel,
	type Engine,
	editEffort,
	editPick,
	editShown,
	editZdrOnly,
	exportProviders,
	importProviders,
	kindLines,
	type ModelChange,
	ModelDetails,
	type ProviderStore,
	parseRowKey,
	providerView,
	type ResolvedOption,
	registryOf,
	registryRows,
	removeModel,
	servedList,
	settingsSnapshot,
	shownKey,
	type UsageName,
	type UseChoices,
	usageView,
} from "@nyaaai/agentic/engine";
import { randomIds } from "@nyaaai/contract/id";
import type { ModelUse, StoredRegistry } from "@nyaaai/contract/shapes/model";
import type { ProviderEntry } from "@nyaaai/contract/shapes/provider";
import type { RefusalCode, TestView } from "@nyaaai/contract/shapes/settings";
import type { UsageRecord } from "@nyaaai/contract/shapes/usage";
import { type Handler, HostRouter, type OwnMessage, type Port, type RouterDeps } from "./channel";

////////////////////////////////
//  Interfaces & Types

export interface StoredSettings {
	entries: readonly ProviderEntry[];
	registry: StoredRegistry;
	/** In screen order. */
	picks: readonly Omit<UseChoices, "options">[];
	zdrOnly: boolean;
}

export type SettingsPlan = (stored: StoredSettings) => ModelChange | RefusalCode;

/** Calls `show` when its test changes. */
export interface ModelTester {
	shown(): TestView | null;
	test: Handler<"test">;
	cancelTest: Handler<"cancelTest">;
	clearTest: Handler<"clearTest">;
}

export interface SettingsHostDeps extends Pick<RouterDeps, "failed" | "other"> {
	engine: Engine;
	store: ProviderStore;
	stored(): StoredSettings;
	/** Plans and writes in call order; null once saved. */
	change(plan: SettingsPlan): Promise<RefusalCode | null>;
	/** Newest first. */
	usage(): Promise<readonly UsageRecord[]>;
	openUrl(url: string): void;
	/** Default: the engine's resolver. */
	options?(use: ModelUse): Promise<readonly ResolvedOption[]>;
	tester?: ModelTester;
	/** Sent before each snapshot. */
	own?(): OwnMessage;
}

export interface SettingsHost {
	show(): void;
	/** The stored settings changed. */
	refresh(): void;
	send(message: OwnMessage): void;
	dispose(): void;
}

////////////////////////////////
//  Constants

const NO_TESTER: ModelTester = {
	shown: () => null,
	test: () => "untestable",
	cancelTest: () => null,
	clearTest: () => null,
};

////////////////////////////////
//  Functions & Helpers

/** Answers one page until disposed. */
export function openSettingsHost(port: Port, d: SettingsHostDeps): SettingsHost {
	const { engine, store } = d;
	const { health, kinds, resolver } = engine;
	const { shown, test, cancelTest, clearTest } = d.tester ?? NO_TESTER;
	const edits = engine.providerEdits(store);
	const details = new ModelDetails();
	const optionsOf = d.options ?? ((use: ModelUse) => resolver.rows(use));
	let options: (readonly ResolvedOption[])[] | null = null;
	let reads = 0;
	let closed = false;

	const show = () => {
		if (closed) return;
		const { entries, registry, picks, zdrOnly } = d.stored();
		if (d.own !== undefined) router.send(d.own());
		router.show(
			settingsSnapshot({
				providers: entries.map((entry) => providerView(entry, health.status(entry.id), kinds)),
				kinds: kindLines(kinds),
				entries,
				stored: registry,
				uses: options && picks.map((pick, at) => ({ ...pick, options: options?.[at] ?? [] })),
				zdrOnly,
				test: shown(),
			}),
		);
	};

	const read = async () => {
		if (closed) return;
		health.checkUnread();
		const turn = ++reads;
		show();
		const held = await Promise.all(d.stored().picks.map(({ use }) => optionsOf(use)));
		if (turn !== reads) return;
		options = held;
		show();
	};
	const refresh = () => void read().catch((error: unknown) => d.failed("options", error));

	const change = async (plan: SettingsPlan) => {
		const refused = await d.change(plan);
		if (refused === null) refresh();
		return refused;
	};

	/** Judged by the options the page shows. */
	const editUse = (edit: typeof editPick, name: string, typed: string) =>
		change(({ entries, registry, picks }) => {
			const at = picks.findIndex(({ use }) => use.name === name);
			const pick = picks[at];
			if (pick === undefined) return "invalid";
			const list = servedList(options?.[at] ?? [], pick.use, registryOf(registry, entries));
			return edit(pick.stored, name, list, typed);
		});

	/** None named: the first that lists models. */
	const browserOf = (id?: string) => {
		for (const incarnation of engine.entries.incarnations()) {
			const { entry } = incarnation;
			const kind = kinds[entry.kind];
			if (kind?.browse === undefined || (id ?? entry.id) !== entry.id) continue;
			return { incarnation, browser: kind.browse(entry, resolver.route(entry), engine.kindDeps(entry.kind)) };
		}
		return undefined;
	};

	const router = new HostRouter(port, {
		handlers: {
			addProvider: async ({ fields }, signal) => {
				const added = await edits.add(fields, signal);
				return typeof added === "string" ? added : null;
			},
			editUrl: ({ entry, url }, signal) => edits.editUrl(entry, url, signal),
			editKey: ({ entry, secret }, signal) => edits.editKey(entry, secret, signal),
			extraUsage: ({ entry, on }) => edits.extraUsage(entry, on),
			removeProvider: ({ entry }) => edits.remove(entry),
			reorderProviders: ({ entries }) => edits.reorder(entries),
			balance: ({ entry }) => {
				const kind = engine.entries.incarnation(entry)?.entry.kind;
				const url = kind && kinds[kind]?.balance;
				if (url === undefined) return "missing";
				d.openUrl(url);
				return null;
			},
			exportProviders: () => ({ file: exportProviders(d.stored().entries) }),
			importProviders: ({ file }, signal) =>
				store.apply({ plan: (stored) => importProviders(stored, file, randomIds) }, signal),
			pick: ({ use, model }) => editUse(editPick, use, model),
			effort: ({ use, effort }) => editUse(editEffort, use, effort),
			addModel: ({ entry, model }) =>
				change(({ registry, entries }) => addModel(registry, entries, entry, model)),
			removeModel: ({ entry, model }) =>
				change(({ registry, entries }) => removeModel(registry, entries, entry, model)),
			showModel: ({ model, shown }) =>
				change(({ registry, entries }) => editShown(registry, entries, model, shown)),
			zdrOnly: ({ on }) => change(({ zdrOnly }) => editZdrOnly(zdrOnly, on)),
			browse: async ({ entry }) => {
				const held = browserOf(entry);
				if (held === undefined) return "noLister";
				const models = await held.browser.list(true).catch(() => undefined);
				return models === undefined ? "unreachable" : { entry: held.incarnation.id, models };
			},
			detail: async ({ entry, model }) => {
				const held = browserOf(entry);
				if (held === undefined) return "noLister";
				const detail = await details.read(held.incarnation, held.browser, model);
				if (detail === undefined) return "missing";
				return detail === null ? "unreachable" : { detail };
			},
			test,
			cancelTest,
			clearTest,
			usage: async ({ ask }) => {
				const { entries, registry } = d.stored();
				const rows = registryRows(registry, entries);
				const name = (key: string): UsageName => {
					const identity = parseRowKey(key);
					const tag = identity?.kind === "local" ? identity.tag : undefined;
					const label = rows.find((row) => row.key === key)?.label ?? tag;
					return { key, display: shownKey(key), ...(label === undefined ? {} : { label }) };
				};
				return { usage: usageView(await d.usage(), ask, name) };
			},
		},
		opened: show,
		incompatible: (version) => d.failed("hello", new Error(`The page's contract is ${version}.`)),
		failed: d.failed,
		...(d.other === undefined ? {} : { other: d.other }),
	});
	const unsubscribe = engine.onRoutesChanged(refresh);
	for (const { id } of engine.entries.incarnations()) health.check(id);
	refresh();
	return {
		show,
		refresh,
		send: (message) => router.send(message),
		dispose: () => {
			closed = true;
			unsubscribe();
			router.dispose();
		},
	};
}
