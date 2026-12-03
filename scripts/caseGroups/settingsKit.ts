// Provider settings kinds of the entry group.

import { boundKey, readBoundKey } from "@nyaaai/agentic/provider/entry";
import { EntryRegistry } from "@nyaaai/agentic/provider/incarnation";
import { Keyring } from "@nyaaai/agentic/provider/keyring";
import { KINDS } from "@nyaaai/agentic/provider/kind";
import { AddLine, ProviderEdits, type ProviderStorage, StoredProviders } from "@nyaaai/agentic/settings/providerEdits";
import { exportProviders, importProviders } from "@nyaaai/agentic/settings/providerFile";
import * as list from "@nyaaai/agentic/settings/providerList";
import { addDraft, addState, providerRow } from "@nyaaai/agentic/settings/providerRows";
import { countedIds } from "@nyaaai/contract/id";
import { z } from "@nyaaai/contract/shape";
import {
	KeyState,
	KindLine,
	ProviderEntry,
	ProviderKindName,
	ProviderPlan,
	ProviderView,
} from "@nyaaai/contract/shapes/provider";
import { kind } from "@nyaaai/testkit/caseGroup";
import { scriptedProviderList } from "@nyaaai/testkit/scriptedPorts";
import { networkOf } from "./localKit";

////////////////////////////////
//  Shapes

const EntryRefusal = z.enum(["invalid", "rejected", "unreachable", "insecure", "changed", "missing"]);

/** The row's or the add line's state. */
const EntryStateText = z.object({
	tone: z.enum(["ok", "warn", "bad"]).exactOptional(),
	text: z.string().exactOptional(),
});

/** What an add gives. */
const EntryAddFields = z.object({
	kind: ProviderKindName,
	plan: ProviderPlan.exactOptional(),
	label: z.string(),
	url: z.string().exactOptional(),
	secret: z.string().exactOptional(),
});

const EntryEdit = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("add"), fields: EntryAddFields }),
	z.object({ kind: z.literal("editUrl"), id: z.string(), url: z.string() }),
	z.object({ kind: z.literal("editKey"), id: z.string(), key: z.string() }),
	z.object({ kind: z.literal("extraUsage"), id: z.string(), on: z.boolean() }),
	z.object({ kind: z.literal("remove"), id: z.string() }),
	z.object({ kind: z.literal("reorder"), ids: z.array(z.string()) }),
]);
type EntryEdit = z.infer<typeof EntryEdit>;

const EntryOutcome = z.enum(["saved", "cancelled", "failed", ...EntryRefusal.options]);
type EntryOutcome = z.infer<typeof EntryOutcome>;

/** A failed write: before the list changed, or after. */
const EntryWriteFails = z.enum(["unwritten", "written"]);

/** What happens while an edit waits at `at`. */
const During = () =>
	z.object({
		/** The kind's check, or the key store. */
		at: z.enum(["check", "key"]),
		event: z.discriminatedUnion("kind", [
			z.object({ kind: z.literal("cancel") }),
			/** Another window writes the list. */
			z.object({ kind: z.literal("list"), entries: z.array(ProviderEntry) }),
			/** Another edit: run to its end at a check, only started at a key store. */
			z.object({ kind: z.literal("edit"), edit: EntryEdit }),
		]),
	});

export const settingsShapes = {
	EntryRefusal,
	EntryStateText,
	EntryAddFields,
	EntryEdit,
	EntryOutcome,
	EntryWriteFails,
};

////////////////////////////////
//  Functions & Helpers

/** Edits over a list, the checks' answers and a store that records. */
function desk(input: {
	entries: readonly ProviderEntry[];
	keys: Readonly<Record<string, string>>;
	states: readonly KeyState[];
}) {
	let entries = input.entries;
	const states = [...input.states];
	const keys = new Map<string, string>();
	for (const entry of input.entries) {
		const key = input.keys[entry.id];
		const text = key === undefined ? undefined : boundKey(entry, key, KINDS);
		if (text !== undefined) keys.set(entry.id, text);
	}
	const log: string[] = [];
	const checks: Array<{ url: string | null; key: string | null }> = [];
	const rechecked: string[] = [];
	/** Each is taken once. */
	const next: { check?: () => Promise<void>; key?: () => Promise<void>; fails?: "unwritten" | "written" } = {};
	const reached = async (at: "check" | "key") => {
		const act = next[at];
		delete next[at];
		await act?.();
	};
	const storage: ProviderStorage = {
		entries: async () => entries,
		write: async (wanted) => {
			const { fails } = next;
			delete next.fails;
			if (fails === "unwritten") throw new Error("Not written.");
			entries = wanted;
			log.push(`list ${wanted.map(({ id }) => id).join(" ")}`);
			if (fails === "written") throw new Error("Written, then failed.");
		},
		storeKey: async (id, text) => {
			await reached("key");
			keys.set(id, text);
			log.push(`store ${id}`);
		},
		removeKey: async (id) => {
			keys.delete(id);
			log.push(`remove ${id}`);
		},
	};
	const held = {
		get: async (id: string) => readBoundKey(keys.get(id) ?? ""),
		onChange: () => () => {},
	};
	const kinds = Object.fromEntries(
		Object.entries(KINDS).map(([name, real]) => [
			name,
			{
				...real,
				check: async (entry: { url?: string }, secret: string | undefined): Promise<KeyState> => {
					checks.push({ url: entry.url ?? null, key: secret ?? null });
					const state = states.shift();
					if (state === undefined) throw new Error("No state left.");
					await reached("check");
					return state;
				},
			},
		]),
	) as typeof KINDS;
	const { deps } = networkOf(0, []);
	const kindDeps = () => deps;
	const edits = new ProviderEdits({
		list: { entries: () => entries },
		store: new StoredProviders(storage),
		keyring: new Keyring({
			keys: held,
			entries: new EntryRegistry({ list: scriptedProviderList(input.entries), keys: held }),
			kinds,
			kindDeps,
		}),
		kinds,
		kindDeps,
		ids: countedIds("new-"),
		recheck: (id) => rechecked.push(id),
	});
	const set = (wanted: readonly ProviderEntry[]) => {
		entries = wanted;
	};
	const end = () => ({
		entries: [...entries],
		keys: [...keys].map(([id, text]) => ({ id, text })).sort((left, right) => (left.id < right.id ? -1 : 1)),
		checks,
		rechecked,
	});
	return { edits, next, log, set, end };
}

async function outcomeOf(edits: ProviderEdits, edit: EntryEdit, cancel: AbortController): Promise<EntryOutcome> {
	const { signal } = cancel;
	const run = async () => {
		switch (edit.kind) {
			case "add": {
				const added = await edits.add(edit.fields, signal);
				return typeof added === "string" ? added : null;
			}
			case "editUrl":
				return edits.editUrl(edit.id, edit.url, signal);
			case "editKey":
				return edits.editKey(edit.id, edit.key, signal);
			case "extraUsage":
				return edits.extraUsage(edit.id, edit.on);
			case "remove":
				return edits.remove(edit.id);
			case "reorder":
				return edits.reorder(edit.ids);
		}
	};
	try {
		return (await run()) ?? "saved";
	} catch (error) {
		return signal.aborted && error === signal.reason ? "cancelled" : "failed";
	}
}

const plannedOf = (planned: list.Planned) =>
	typeof planned === "string" ? { entries: null, refused: planned } : { entries: [...planned], refused: null };

////////////////////////////////
//  Kinds

export const settingsKinds = {
	/** Each view's row over the lines. */
	row: kind(
		z.object({ lines: z.array(KindLine), views: z.array(ProviderView) }),
		z.object({
			rows: z.array(
				z.object({
					kindLabel: z.string(),
					label: z.string(),
					state: EntryStateText,
					facts: z.string().exactOptional(),
					extraUsage: z.boolean().exactOptional(),
					actions: z.array(z.enum(["balance", "extraUsage", "editUrl", "editKey", "remove"])),
				}),
			),
		}),
		(input) => ({ rows: input.views.map((view) => providerRow(view, input.lines)) }),
	),
	/** What the add line says of each state; null is none. */
	addState: kind(
		z.object({ states: z.array(KeyState.nullable()) }),
		z.object({ states: z.array(EntryStateText) }),
		(input) => ({ states: input.states.map(addState) }),
	),
	addDraft: kind(
		z.object({
			rows: z.array(
				z.object({
					line: KindLine,
					typed: z.object({
						label: z.string(),
						value: z.string(),
						key: z.string(),
						checking: z.boolean(),
					}),
				}),
			),
		}),
		z.object({ drafts: z.array(z.object({ ready: z.boolean(), fields: EntryAddFields })) }),
		(input) => ({ drafts: input.rows.map(({ line, typed }) => addDraft(line, typed)) }),
	),
	/** Each change over the same stored list. */
	change: kind(
		z.object({
			stored: z.array(ProviderEntry),
			changes: z.array(
				z.discriminatedUnion("kind", [
					z.object({ kind: z.literal("add"), entry: ProviderEntry }),
					z.object({
						kind: z.literal("edit"),
						id: z.string(),
						patch: z.object({
							kind: ProviderKindName.exactOptional(),
							plan: ProviderPlan.exactOptional(),
							label: z.string().exactOptional(),
							url: z.string().exactOptional(),
						}),
					}),
					z.object({ kind: z.literal("extraUsage"), id: z.string(), on: z.boolean() }),
					z.object({ kind: z.literal("remove"), id: z.string() }),
					z.object({ kind: z.literal("reorder"), ids: z.array(z.string()) }),
				]),
			),
		}),
		z.object({
			results: z.array(
				z.object({ entries: z.array(ProviderEntry).nullable(), refused: EntryRefusal.nullable() }),
			),
		}),
		({ stored, changes }) => ({
			results: changes.map((change) => {
				if (change.kind === "add") return plannedOf(list.addEntry(stored, change.entry));
				if (change.kind === "edit") return plannedOf(list.editEntry(stored, change.id, change.patch));
				if (change.kind === "extraUsage") return plannedOf(list.setExtraUsage(stored, change.id, change.on));
				if (change.kind === "remove") return plannedOf(list.removeEntry(stored, change.id));
				return plannedOf(list.reorderEntries(stored, change.ids));
			}),
		}),
	),
	exportFile: kind(z.object({ entries: z.array(ProviderEntry) }), z.object({ text: z.string() }), (input) => ({
		text: exportProviders(input.entries),
	})),
	/** Each file over the same stored list; new ids are `new-1` and on, per file. */
	importFile: kind(
		z.object({ stored: z.array(ProviderEntry), files: z.array(z.string()) }),
		z.object({
			results: z.array(
				z.object({ entries: z.array(ProviderEntry).nullable(), refused: EntryRefusal.nullable() }),
			),
		}),
		(input) => ({
			results: input.files.map((text) => plannedOf(importProviders(input.stored, text, countedIds("new-")))),
		}),
	),
	/** Edits one after another. Checks answer `states` in the order asked; new ids are `new-1` and on. */
	edits: kind(
		z.object({
			entries: z.array(ProviderEntry),
			/** Each bound to its entry. */
			keys: z.record(z.string(), z.string()),
			states: z.array(KeyState),
			steps: z.array(
				z.object({
					edit: EntryEdit,
					during: During().exactOptional(),
					fails: EntryWriteFails.exactOptional(),
				}),
			),
		}),
		z.object({
			steps: z.array(
				z.object({
					outcome: EntryOutcome,
					/** The other edit's. */
					other: EntryOutcome.nullable(),
					/** What the store did: `store` and `remove` a key, `list` the ids written. */
					log: z.array(z.string()),
				}),
			),
			entries: z.array(ProviderEntry),
			keys: z.array(z.object({ id: z.string(), text: z.string() })),
			checks: z.array(z.object({ url: z.string().nullable(), key: z.string().nullable() })),
			rechecked: z.array(z.string()),
		}),
		async (input) => {
			const held = desk(input);
			const steps = [];
			for (const { edit, during, fails } of input.steps) {
				const cancel = new AbortController();
				let other: Promise<EntryOutcome> | undefined;
				if (fails !== undefined) held.next.fails = fails;
				if (during !== undefined) {
					const { at, event } = during;
					held.next[at] = async () => {
						if (event.kind === "cancel") cancel.abort();
						else if (event.kind === "list") held.set(event.entries);
						else {
							other = outcomeOf(held.edits, event.edit, new AbortController());
							if (at === "check") await other;
						}
					};
				}
				const outcome = await outcomeOf(held.edits, edit, cancel);
				steps.push({ outcome, other: (await other) ?? null, log: held.log.splice(0) });
			}
			return { steps, ...held.end() };
		},
	),
	/** The states one add line shows, over an empty list. */
	addLine: kind(
		z.object({
			states: z.array(KeyState),
			adds: z.array(
				z.object({
					fields: EntryAddFields,
					/** At its check: the same add again, or the page closes. */
					during: z.enum(["add", "dispose"]).exactOptional(),
					fails: EntryWriteFails.exactOptional(),
				}),
			),
		}),
		z.object({
			shown: z.array(KeyState.nullable()),
			added: z.string().nullable(),
			entries: z.array(ProviderEntry),
		}),
		async (input) => {
			const held = desk({ entries: [], keys: {}, states: input.states });
			const shown: Array<KeyState | null> = [];
			const line = new AddLine(held.edits, () => shown.push(line.state));
			for (const { fields, during, fails } of input.adds) {
				if (fails !== undefined) held.next.fails = fails;
				if (during !== undefined)
					held.next.check = async () => {
						if (during === "add") await line.add(fields);
						else line.dispose();
					};
				await line.add(fields);
			}
			return { shown, added: line.added ?? null, entries: held.end().entries };
		},
	),
};
