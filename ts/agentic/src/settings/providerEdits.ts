// Provider edits: typed fields are checked, then saved.

import { BUDGETS, span } from "@nyaaai/contract/fetch";
import type { Ids } from "@nyaaai/contract/id";
import { canonicalJson } from "@nyaaai/contract/json";
import type { ProviderList } from "@nyaaai/contract/providerList";
import type { EntryFields, KeyState, ProviderEntry, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import type { AddFields } from "@nyaaai/contract/shapes/settings";
import { trimText } from "@nyaaai/contract/text";
import { boundKey, keyBindingOf, parseEntry } from "../provider/entry";
import { checkTyped, type Keyring } from "../provider/keyring";
import type { KindDeps, ProviderKind } from "../provider/kind";
import {
	addEntry,
	editEntry,
	type Planned,
	type Refusal,
	removeEntry,
	reorderEntries,
	setExtraUsage,
} from "./providerList";

////////////////////////////////
//  Interfaces & Types

/** A key stored before the list write, or removed after it. */
export type KeyChange = { kind: "store"; id: string; text: string } | { kind: "remove"; id: string };

export interface ProviderChange {
	/** Planned once before the key store, again right before the write. */
	plan(stored: readonly ProviderEntry[]): Planned;
	key?: KeyChange;
}

export interface ProviderStore {
	/** One change at a time; null once saved. A cancel counts until the key store begins. */
	apply(change: ProviderChange, signal?: AbortSignal): Promise<Refusal | null>;
}

/** A host's plain storage of the list and its keys. */
export interface ProviderStorage {
	/** Read fresh: another window may have written. */
	entries(): Promise<readonly ProviderEntry[]>;
	write(entries: readonly ProviderEntry[]): Promise<void>;
	storeKey(id: string, text: string): Promise<void>;
	removeKey(id: string): Promise<void>;
}

export interface ProviderEditsDeps {
	list: Pick<ProviderList, "entries">;
	store: ProviderStore;
	keyring: Pick<Keyring, "read">;
	kinds: Partial<Record<ProviderKindName, ProviderKind>>;
	kindDeps(kind: ProviderKindName): KindDeps;
	/** Names new entries. */
	ids: Ids;
	/** Checks a saved entry again. */
	recheck(id: string): void;
}

////////////////////////////////
//  Constants

/** Any valid id; only the fields are read. */
const PROBE_ID = "new";

////////////////////////////////
//  Classes

/** The store over a host's plain storage. */
export class StoredProviders implements ProviderStore {
	private tail: Promise<unknown> = Promise.resolve();

	constructor(private readonly storage: ProviderStorage) {}

	apply(change: ProviderChange, signal?: AbortSignal): Promise<Refusal | null> {
		const turn = this.tail.then(() => this.run(change, signal));
		this.tail = turn.catch(() => {});
		return turn;
	}

	private async run(change: ProviderChange, signal: AbortSignal | undefined): Promise<Refusal | null> {
		const { key } = change;
		const first = change.plan(await this.storage.entries());
		if (typeof first === "string") return first;
		signal?.throwIfAborted();
		let refused: Refusal | null;
		try {
			if (key?.kind === "store") await this.storage.storeKey(key.id, key.text);
			refused = await this.write(change);
		} catch (error) {
			await this.dropUnlisted(key).catch(() => {});
			throw error;
		}
		if (refused !== null) await this.dropUnlisted(key);
		else if (key?.kind === "remove") await this.storage.removeKey(key.id);
		return refused;
	}

	private async write(change: ProviderChange): Promise<Refusal | null> {
		const stored = await this.storage.entries();
		const next = change.plan(stored);
		if (typeof next === "string") return next;
		if (canonicalJson(next) !== canonicalJson(stored)) await this.storage.write(next);
		return null;
	}

	/** A failed write may have landed. */
	private async dropUnlisted(key: KeyChange | undefined): Promise<void> {
		if (key === undefined) return;
		const listed = (await this.storage.entries()).some((entry) => entry.id === key.id);
		if (!listed) await this.storage.removeKey(key.id);
	}
}

/** Rejects with a cancel's reason or the store's failure. */
export class ProviderEdits {
	constructor(private readonly d: ProviderEditsDeps) {}

	async add(typed: AddFields, signal: AbortSignal): Promise<ProviderEntry | Refusal> {
		const read = this.read(typed);
		if (read === undefined) return "invalid";
		const { secret } = read;
		const refused = await this.check(read.entry, secret, signal);
		if (refused !== null) return refused;
		const entry = { ...read.entry, id: this.d.ids.newId() };
		const text = secret === undefined ? undefined : boundKey(entry, secret, this.d.kinds);
		const change: ProviderChange = {
			plan: (stored) => addEntry(stored, entry),
			...(text === undefined ? {} : { key: { kind: "store", id: entry.id, text } }),
		};
		return (await this.d.store.apply(change, signal)) ?? entry;
	}

	/** An address that rejects the key is saved. */
	async editUrl(id: string, typed: string, signal: AbortSignal): Promise<Refusal | null> {
		const entry = this.listed(id);
		if (entry === undefined) return "missing";
		const url = trimText(typed);
		if (url === "" || this.d.kinds[entry.kind]?.field !== "url") return "invalid";
		const edited = parseEntry({ ...entry, url });
		if (edited === undefined) return "invalid";
		const key = await this.d.keyring.read(edited);
		if (key.kind === "insecure") return "insecure";
		const refused = await this.check(edited, key.kind === "key" ? key.key : undefined, signal);
		if (refused !== null && refused !== "rejected") return refused;
		const plan = (stored: readonly ProviderEntry[]) => editEntry(stored, id, { kind: entry.kind, url });
		return this.saved(id, { plan }, signal);
	}

	/** Checked at the entry's own address. */
	async editKey(id: string, typed: string, signal: AbortSignal): Promise<Refusal | null> {
		const entry = this.listed(id);
		if (entry === undefined) return "missing";
		const { kinds } = this.d;
		const secret = trimText(typed);
		const text = boundKey(entry, secret, kinds);
		if (secret === "" || text === undefined) return "invalid";
		const refused = await this.check(entry, secret, signal);
		if (refused !== null) return refused;
		const binding = keyBindingOf(entry, kinds);
		const plan = (stored: readonly ProviderEntry[]): Planned => {
			const held = stored.find((each) => each.id === id);
			if (held === undefined) return "missing";
			return keyBindingOf(held, kinds) === binding ? stored : "changed";
		};
		return this.saved(id, { plan, key: { kind: "store", id, text } }, signal);
	}

	extraUsage(id: string, on: boolean): Promise<Refusal | null> {
		return this.d.store.apply({ plan: (stored) => setExtraUsage(stored, id, on) });
	}

	/** An id no longer listed still loses its key. */
	remove(id: string): Promise<Refusal | null> {
		return this.d.store.apply({ plan: (stored) => removeEntry(stored, id), key: { kind: "remove", id } });
	}

	/** `ids` as the person saw them. */
	reorder(ids: readonly string[]): Promise<Refusal | null> {
		return this.d.store.apply({ plan: (stored) => reorderEntries(stored, ids) });
	}

	private listed(id: string): ProviderEntry | undefined {
		return this.d.list.entries().find((entry) => entry.id === id);
	}

	/** An unchanged value changes nothing health sees. */
	private async saved(id: string, change: ProviderChange, signal: AbortSignal): Promise<Refusal | null> {
		const refused = await this.d.store.apply(change, signal);
		if (refused === null) this.d.recheck(id);
		return refused;
	}

	/** The typed fields as an entry, and the key they carry. */
	private read(typed: AddFields): { entry: ProviderEntry; secret?: string } | undefined {
		const kind = this.d.kinds[typed.kind];
		if (kind === undefined) return undefined;
		const plan = kind.plans?.find((each) => each.plan === typed.plan);
		const url = trimText(typed.url ?? "");
		const secret = trimText(typed.secret ?? "");
		if (kind.field === "key" && secret === "") return undefined;
		const entry = parseEntry({
			id: PROBE_ID,
			kind: typed.kind,
			label: trimText(typed.label) || (plan?.label ?? kind.label),
			...(plan === undefined ? {} : { plan: plan.plan }),
			...(kind.field === "url" && url !== "" ? { url } : {}),
		});
		if (entry === undefined) return undefined;
		const carried = secret !== "" && (kind.field === "key" || kind.optionalKey === true);
		return { entry, ...(carried ? { secret } : {}) };
	}

	/** Null when the kind accepts. */
	private async check(fields: EntryFields, secret: string | undefined, signal: AbortSignal): Promise<Refusal | null> {
		const deps = this.d.kindDeps(fields.kind);
		const limit = span(deps.scheduler, (deps.budgets ?? BUDGETS).keyCheck, signal);
		const state = await checkTyped(this.d.kinds, fields, secret, deps, limit)
			.catch((): KeyState => ({ kind: "unreachable" }))
			.finally(() => limit.clear());
		signal.throwIfAborted();
		if (state.kind === "ok") return null;
		if (state.kind === "insecure") return "insecure";
		return state.kind === "rejected" || state.kind === "none" ? "rejected" : "unreachable";
	}
}

/** One page's add line: checking, then any refusal. */
export class AddLine {
	/** Null before any add and once added. */
	state: KeyState | null = null;
	/** The last add's entry. */
	added: string | undefined;
	private readonly abort = new AbortController();

	constructor(
		private readonly edits: Pick<ProviderEdits, "add">,
		private readonly changed: () => void,
	) {}

	get checking(): boolean {
		return this.state?.kind === "checking";
	}

	/** Ignored while an add is checking. */
	async add(typed: AddFields): Promise<void> {
		if (this.checking) return;
		this.state = { kind: "checking" };
		this.changed();
		const outcome = await this.edits.add(typed, this.abort.signal).catch((): Refusal => "unreachable");
		if (this.abort.signal.aborted) return;
		if (typeof outcome !== "string") {
			this.state = null;
			this.added = outcome.id;
		} else this.state = { kind: outcome === "missing" || outcome === "changed" ? "invalid" : outcome };
		this.changed();
	}

	dispose(): void {
		this.abort.abort();
	}
}
