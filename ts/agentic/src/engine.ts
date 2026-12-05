// The model core wired once over a host's ports, and what a host needs beside it.

import type { EntryKeys } from "@nyaaai/contract/entryKeys";
import { type BudgetChanges, budgetTable } from "@nyaaai/contract/fetch";
import type { Ids } from "@nyaaai/contract/id";
import type { ModelRegistry } from "@nyaaai/contract/modelRegistry";
import type { ProviderList } from "@nyaaai/contract/providerList";
import type { HealthChange } from "@nyaaai/contract/shapes/health";
import type { ProviderEntry, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import type { Scheduler } from "@nyaaai/contract/time";
import type { UsageSink } from "@nyaaai/contract/usageSink";
import { ProviderHealth } from "./health/health";
import { told } from "./kinds/join";
import { RequestLifecycle } from "./lifecycle/lifecycle";
import type { RetryPolicy } from "./lifecycle/retry";
import { EntryRegistry } from "./provider/incarnation";
import { Keyring } from "./provider/keyring";
import { KINDS, type KindDeps, type ProviderKind } from "./provider/kind";
import { ModelResolver } from "./provider/resolver";
import { ProviderEdits, type ProviderEditsDeps, type ProviderStore } from "./settings/providerEdits";
import { type Meter, providerMeter } from "./usage/meter";
import { StatsQueue } from "./usage/stats";

////////////////////////////////
//  Exports

export {
	Conversation,
	type ConversationDeps,
	type ConversationEngine,
	type ConversationHost,
	open,
} from "./conversation/conversation";
export { EFFORTS, resolveEffort } from "./effort";
export { failed, failureOf } from "./failure";
export { platformFetch } from "./fetch";
export type { Gate } from "./health/health";
export {
	type Attempt,
	type Call,
	type Ended,
	type Metered,
	meteredOf,
	notice,
	type Observer,
	type RunRoute,
	STOPPED,
} from "./lifecycle/lifecycle";
export { NOTICE_LIFETIME, RetryPolicy } from "./lifecycle/retry";
export { MODELS } from "./models/curated";
export {
	curatedUnder,
	failedGate,
	modelList,
	parseRegistry,
	parseTestRecord,
	passed,
	type RegistrySettings,
	registryFor,
	registryOf,
	registryRows,
	select,
	testedUnder,
} from "./models/registry";
export { parseRowKey, rowKey, servedIdOf, shownId, shownKey } from "./models/rowKey";
export { ANALYSIS, CHAT, COMPACTION } from "./models/uses";
export { runEffort, tiersOf } from "./models/view";
export { contextLengthText, overloadedText, unavailableText } from "./noticeText";
export { SKIP_REASONS } from "./provider/disposition";
export {
	boundKey,
	isEntryId,
	keyBindingOf,
	PROVIDER_KINDS,
	PROVIDER_PLANS,
	parseEntries,
	parseEntry,
	readBoundKey,
	sameOrigin,
	secretKey,
	takesKey,
} from "./provider/entry";
export type { Incarnation } from "./provider/incarnation";
export { checkTyped, type VouchedRead, vouchedKeys } from "./provider/keyring";
export { type Browser, kindLines, type Pins, providerView, type Tester } from "./provider/kind";
export {
	type Candidates,
	type Catalog,
	type Plan,
	type Resolved,
	type ResolvedOption,
	type Routes,
	type Served,
	servedBy,
} from "./provider/resolver";
export { cleanSchema, nullableOptionals, withoutNulls } from "./schemaProjection";
export { ModelDetails } from "./settings/modelDetails";
export {
	addModel,
	editEffort,
	editPick,
	editShown,
	editZdrOnly,
	type ModelChange,
	planRecord,
	type RecordPlan,
	removeModel,
} from "./settings/modelEdits";
export {
	modelOption,
	modelTable,
	pickOf,
	reachRefusal,
	recordViews,
	type StoredPick,
	servedList,
	testRefusal,
	testVerdict,
} from "./settings/models";
export { type ProviderChange, type ProviderStorage, StoredProviders } from "./settings/providerEdits";
export { exportProviders, importProviders } from "./settings/providerFile";
export type { Refusal } from "./settings/providerList";
export { type SnapshotParts, settingsSnapshot, type UseChoices } from "./settings/snapshot";
export { type FailureBilled, type ReplyCall, replyCalls, replyText, StepAssembler } from "./step";
export type { Transport } from "./transport";
export { price, stepCost, wantsLongCache } from "./usage/cost";
export { type Feature, KNOWN_FEATURES, onBehalfOf } from "./usage/meter";
export { callRecordOf, dayOf, linesOf, lineText, statsLineOf } from "./usage/record";
export { type UsageName, usageView } from "./usage/view";
export type {
	Engine,
	EntryRegistry,
	KindDeps,
	Meter,
	ModelResolver,
	ProviderEdits,
	ProviderHealth,
	ProviderKind,
	ProviderStore,
	StatsQueue,
};
export { KINDS, RequestLifecycle };

////////////////////////////////
//  Interfaces & Types

/** What only a host can give. */
export interface EngineDeps {
	/** Priority order; the first row of an id wins. */
	list: ProviderList;
	keys: EntryKeys;
	registry: ModelRegistry;
	usage: UsageSink;
	/** The host's `Fetch` runs on it too. */
	scheduler: Scheduler;
	/** Asked each time a part needs it; the engine's scheduler and budgets replace its own. */
	kindDeps(kind: ProviderKindName): KindDeps;
	/** Read live. */
	zdrOnly(): boolean;
	/** Names the gate, then each added entry. */
	ids: Ids;
	/** Default `KINDS`. */
	kinds?: Partial<Record<ProviderKindName, ProviderKind>>;
	retry?: RetryPolicy;
	/** Changes to the presets, for every part. */
	budgets?: BudgetChanges;
}

////////////////////////////////
//  Classes

/** The wired parts; made by `composeEngine`. */
class Engine {
	readonly entries: EntryRegistry;
	readonly health: ProviderHealth;
	readonly resolver: ModelResolver;
	readonly stats: StatsQueue;
	readonly meter: Meter;
	readonly lifecycle: RequestLifecycle;
	readonly kinds: Partial<Record<ProviderKindName, ProviderKind>>;
	/** What a kind's route is made with. */
	readonly kindDeps: (kind: ProviderKindName) => KindDeps;
	private readonly editing: Omit<ProviderEditsDeps, "store">;
	private readonly unsubscribe: Array<() => void>;
	/** One holder per subscription. */
	private readonly listeners = new Set<{ tell: () => void }>();
	private restoring: Promise<void> | undefined;
	/** Restores and key changes so far. */
	private begun = 0;
	private started = false;
	private disposed = false;

	constructor(d: EngineDeps) {
		const { scheduler, usage } = d;
		const budgets = budgetTable(d.budgets);
		const kindDeps = (kind: ProviderKindName): KindDeps => ({ ...d.kindDeps(kind), scheduler, budgets });
		const kinds = d.kinds ?? KINDS;
		this.kinds = kinds;
		this.kindDeps = kindDeps;
		this.entries = new EntryRegistry({ list: d.list, keys: d.keys });
		this.health = new ProviderHealth({
			scheduler,
			ids: d.ids,
			entries: this.entries,
			keys: d.keys,
			kinds,
			kindDeps,
			budgets,
		});
		this.editing = {
			list: d.list,
			keyring: new Keyring({ keys: d.keys, entries: this.entries, kinds, kindDeps }),
			kinds,
			kindDeps,
			ids: d.ids,
			recheck: (id) => this.health.check(id),
		};
		this.resolver = new ModelResolver({
			entries: this.entries,
			keys: this.health.entryKeys,
			registry: d.registry,
			kinds,
			kindDeps,
			zdrOnly: () => d.zdrOnly(),
			refreshed: (entry) => this.refreshed(entry),
		});
		this.stats = new StatsQueue({
			scheduler,
			usage,
			budgets,
			read: async (id, path, span) => {
				const entry = this.delayed(id);
				if (entry === undefined) throw new Error("The serving entry is gone.");
				return this.resolver.route(entry).transport.getJson(path, span, "stored");
			},
		});
		this.meter = providerMeter({
			usage,
			health: this.health,
			stats: (id, generationId, call) => {
				if (this.delayed(call.entry) !== undefined) this.stats.add(id, generationId, call.at, call.entry);
			},
		});
		this.lifecycle = new RequestLifecycle({
			gate: this.health,
			meter: this.meter,
			scheduler,
			budgets,
			...(d.retry === undefined ? {} : { retry: d.retry }),
		});
		const changed = () => this.changed();
		this.unsubscribe = [
			// After the registry's own, so it is up to date.
			d.list.onChange(changed),
			this.entries.onKeyChange(changed),
			this.health.onChange((change) => this.healthChanged(change)),
			d.registry.onChange(changed),
		];
	}

	/** Runs the start-up effects once; answers at once. */
	start(): void {
		if (this.started || this.disposed) return;
		this.started = true;
		this.begun += 1;
		// Held first: the port may ask `idle`.
		let settle: (restore: Promise<void>) => void = () => {};
		this.restoring = new Promise((resolve) => {
			settle = resolve;
		});
		settle(this.stats.restore((id) => this.delayed(id) !== undefined));
	}

	/** Settles when no restore, key check or stats read is running. */
	async idle(): Promise<void> {
		for (;;) {
			const { begun } = this;
			await this.restoring;
			await this.health.idle();
			await this.stats.idle();
			if (begun === this.begun) return;
		}
	}

	/** Edits of the engine's list, saved through `store`. */
	providerEdits(store: ProviderStore): ProviderEdits {
		return new ProviderEdits({ ...this.editing, store });
	}

	/** Told at least once after a change, never how often; returns unsubscribe. */
	onRoutesChanged(listener: () => void): () => void {
		const held = { tell: listener };
		this.listeners.add(held);
		return () => {
			this.listeners.delete(held);
		};
	}

	/** Tells no listener after; calls and runs are their caller's to cancel. */
	dispose(): void {
		if (this.disposed) return;
		this.disposed = true;
		this.listeners.clear();
		for (const off of this.unsubscribe) off();
		this.stats.dispose();
		this.resolver.dispose();
		this.health.dispose();
		this.entries.dispose();
	}

	/** The listed entry, when its kind has delayed stats. */
	private delayed(id: string | undefined): ProviderEntry | undefined {
		const entry = id === undefined ? undefined : this.entries.incarnation(id)?.entry;
		return entry !== undefined && this.kinds[entry.kind]?.stats === true ? entry : undefined;
	}

	/** A listener may dispose the engine. */
	private changed(): void {
		for (const held of [...this.listeners]) {
			if (this.disposed) return;
			if (this.listeners.has(held)) told(held.tell);
		}
	}

	private healthChanged(change: HealthChange): void {
		if (this.disposed || !change.changed.includes("key")) return;
		this.begun += 1;
		const entry = this.entries.incarnation(change.entry)?.entry;
		// A server that answers is listed again.
		if (entry !== undefined && this.health.status(entry.id).kind === "ok")
			told(() => this.resolver.route(entry).catalog.rediscover?.());
		this.changed();
	}

	private refreshed(entry: ProviderEntry): void {
		// A server that listed its models answers.
		if (this.kinds[entry.kind]?.field === "url" && this.health.status(entry.id).kind === "unreachable")
			this.health.check(entry.id);
		this.changed();
	}
}

////////////////////////////////
//  Functions & Helpers

/** Reads the list, subscribes and takes the gate's id; nothing else runs until `start` or a call. */
export function composeEngine(d: EngineDeps): Engine {
	return new Engine(d);
}
