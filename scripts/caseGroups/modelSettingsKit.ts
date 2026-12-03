// Model settings kinds of the registry group.

import { parseRegistry, registryFor, registryOf, registryRows } from "@nyaaai/agentic/models/registry";
import type { ResolvedOption } from "@nyaaai/agentic/provider/resolver";
import * as edits from "@nyaaai/agentic/settings/modelEdits";
import {
	modelOption,
	modelTable,
	pickOf,
	reachRefusal,
	recordViews,
	type StoredPick,
	servedList,
	testRefusal,
} from "@nyaaai/agentic/settings/models";
import { settingsSnapshot } from "@nyaaai/agentic/settings/snapshot";
import { refusalText, statusText } from "@nyaaai/agentic/settings/text";
import { z } from "@nyaaai/contract/shape";
import { type BrowseModel, ModelUse, Price, TestRecord, Via } from "@nyaaai/contract/shapes/model";
import { KeyReach, ProviderKindName } from "@nyaaai/contract/shapes/provider";
import { type RefusalCode, SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { Effort } from "@nyaaai/contract/shapes/step";
import { kind } from "@nyaaai/testkit/caseGroup";

////////////////////////////////
//  Shapes

const SettingsRefusal = z.enum([
	"invalid",
	"rejected",
	"unreachable",
	"insecure",
	"changed",
	"missing",
	"noKey",
	"keyUnread",
	"notOffered",
	"noEffort",
	"notInTable",
	"notAdded",
	"notPassed",
	"notRecordable",
	"badRecord",
	"testRunning",
	"noLister",
	"untestable",
	"noTools",
	"noZdrHost",
]);

const SettingsStatus = z.enum(["ok", "retired", "noZdrHost", "noTools", "unknown"]);

const SettingsRaw = z.object({
	records: z.record(z.string(), z.record(z.string(), z.unknown())),
	added: z.record(z.string(), z.array(z.string())),
	hidden: z.array(z.string()),
});

const SettingsEntry = z.object({ id: z.string(), kind: ProviderKindName, label: z.string() });

/** A registry row as a resolver sees it. */
const SettingsSeen = z.object({
	key: z.string(),
	status: SettingsStatus,
	via: Via.exactOptional(),
	price: z.union([Price, z.literal("free"), z.literal("unknown")]).exactOptional(),
	promptLimit: z.number().exactOptional(),
	efforts: z.array(Effort).exactOptional(),
	hosts: z.array(z.string()).exactOptional(),
	dataKept: z.literal(true).exactOptional(),
	cache: z.enum(["implicit", "explicit"]).exactOptional(),
});

const SettingsPick = z.object({ key: z.string(), effort: Effort.exactOptional() });

const SettingsGate = z.enum(["toolPlus", "recovery", "reasoning"]);

const SettingsCache = z.enum(["implicit", "explicit", "none"]);

const SettingsRange = () => z.tuple([z.number(), z.number()]);

const SettingsRow = z.object({
	key: z.string(),
	display: z.string(),
	label: z.string(),
	via: Via.exactOptional(),
	addedBy: z.string().exactOptional(),
	shown: z.boolean(),
	status: SettingsStatus,
	warning: z.string().exactOptional(),
	context: z.number().exactOptional(),
	prompt: SettingsRange().exactOptional(),
	completion: SettingsRange().exactOptional(),
	tools: z.boolean(),
	schema: z.boolean(),
	reasoning: z.boolean(),
	cache: SettingsCache,
});

const SettingsEdit = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("pick"), key: z.string() }),
	z.object({ kind: z.literal("effort"), effort: z.string() }),
	z.object({ kind: z.literal("shown"), key: z.string(), shown: z.boolean() }),
	z.object({ kind: z.literal("add"), entry: z.string(), key: z.string() }),
	z.object({ kind: z.literal("remove"), entry: z.string(), key: z.string() }),
	z.object({ kind: z.literal("zdrOnly"), on: z.boolean() }),
	z.object({
		kind: z.literal("record"),
		entry: z.string(),
		key: z.string(),
		label: z.string(),
		toolPlus: z.enum(["pass", "fail"]),
	}),
]);
type SettingsEdit = z.infer<typeof SettingsEdit>;

const SettingsChange = z.object({
	pick: z.object({ use: z.string(), key: z.string() }).exactOptional(),
	effort: z.object({ use: z.string(), effort: Effort }).exactOptional(),
	added: z.record(z.string(), z.array(z.string())).exactOptional(),
	hidden: z.array(z.string()).exactOptional(),
	zdrOnly: z.boolean().exactOptional(),
	record: TestRecord.exactOptional(),
});

export const modelSettingsShapes = {
	SettingsRefusal,
	SettingsStatus,
	SettingsRaw,
	SettingsEntry,
	SettingsSeen,
	SettingsPick,
	SettingsGate,
	SettingsCache,
	SettingsRow,
	SettingsEdit,
	SettingsChange,
};

////////////////////////////////
//  Functions & Helpers

type Raw = z.infer<typeof SettingsRaw>;
type Entries = ReadonlyArray<z.infer<typeof SettingsEntry>>;

function optionsOf(raw: Raw, entries: Entries, seen: ReadonlyArray<z.infer<typeof SettingsSeen>>): ResolvedOption[] {
	const rows = registryRows(parseRegistry(raw, entries), entries);
	return seen.map(({ key, via, efforts, ...facts }) => {
		const row = rows.find((each) => each.key === key);
		if (row === undefined) throw new Error(`No row ${key}.`);
		const view = { row, efforts: efforts ?? [], hosts: [], ...facts };
		return { key, view, ...(via === undefined ? {} : { via }) };
	});
}

function recordOf(label: string, toolPlus: "pass" | "fail"): TestRecord {
	return {
		label,
		date: "2026-01-01",
		cost: 0.01,
		checks: { toolPlus, recovery: "pass", reasoning: "n/a", schema: "pass" },
		reasoning: false,
		cache: "none",
		verifiedPrice: { prompt: 1, completion: 2 },
	};
}

/** A model as its browser lists it. */
const browsed = (model: Pick<BrowseModel, "id" | "curated" | "tools" | "retestable">): BrowseModel => ({
	display: model.id,
	label: model.id,
	description: "",
	inputs: [],
	outputs: [],
	parameters: [],
	price: "unknown",
	...model,
});

////////////////////////////////
//  Kinds

export const modelSettingsKinds = {
	/** One use's list, and each stored pick over it. */
	modelPicks: kind(
		z.object({
			raw: SettingsRaw,
			entries: z.array(SettingsEntry),
			use: ModelUse,
			seen: z.array(SettingsSeen),
			picks: z.array(SettingsPick),
		}),
		z.object({
			options: z.array(
				z.object({
					key: z.string(),
					label: z.string(),
					via: Via,
					facts: z.string(),
					efforts: z.array(Effort),
				}),
			),
			picks: z.array(
				z.object({ picked: z.string().exactOptional(), marked: z.boolean(), effort: Effort.exactOptional() }),
			),
		}),
		({ raw, entries, use, seen, picks }) => {
			const registry = registryOf(parseRegistry(raw, entries), entries);
			const list = servedList(optionsOf(raw, entries, seen), use, registry);
			return { options: list.map(modelOption), picks: picks.map((stored) => pickOf(stored, list)) };
		},
	),
	modelTable: kind(
		z.object({ raw: SettingsRaw, entries: z.array(SettingsEntry), seen: z.array(SettingsSeen) }),
		z.object({
			groups: z.array(
				z.object({ entry: z.string().exactOptional(), label: z.string(), rows: z.array(SettingsRow) }),
			),
			records: z.record(
				z.string(),
				z.record(
					z.string(),
					z.object({
						verdict: z.discriminatedUnion("kind", [
							z.object({ kind: z.literal("passed") }),
							z.object({ kind: z.literal("failed"), gate: SettingsGate }),
						]),
						added: z.boolean(),
						checks: TestRecord.shape.checks,
						cache: SettingsCache,
						cost: z.number(),
						estimated: z.boolean(),
						date: z.string(),
					}),
				),
			),
		}),
		({ raw, entries, seen }) => {
			const stored = parseRegistry(raw, entries);
			return {
				groups: modelTable(optionsOf(raw, entries, seen), stored, entries),
				records: recordViews(stored, entries),
			};
		},
	),
	settingsSnapshot: kind(
		z.object({
			raw: SettingsRaw,
			entries: z.array(SettingsEntry),
			/** Null until the rows load. */
			uses: z.array(z.object({ use: ModelUse, seen: z.array(SettingsSeen), stored: SettingsPick })).nullable(),
			/** Passed on as they are. */
			host: SettingsSnapshot.pick({ providers: true, kinds: true, zdrOnly: true, test: true }),
		}),
		z.object({ snapshot: SettingsSnapshot }),
		({ raw, entries, uses, host }) => ({
			snapshot: settingsSnapshot({
				...host,
				entries,
				stored: parseRegistry(raw, entries),
				uses:
					uses?.map(({ use, seen, stored }) => ({ use, stored, options: optionsOf(raw, entries, seen) })) ??
					null,
			}),
		}),
	),
	/** Each edit runs over what the edits before it stored. */
	modelEdits: kind(
		z.object({
			raw: SettingsRaw,
			entries: z.array(SettingsEntry),
			use: ModelUse,
			seen: z.array(SettingsSeen),
			pick: SettingsPick,
			zdrOnly: z.boolean(),
			edits: z.array(SettingsEdit),
		}),
		z.object({
			steps: z.array(
				z.object({ refused: SettingsRefusal.exactOptional(), change: SettingsChange.exactOptional() }),
			),
		}),
		({ raw: initial, entries, use, seen, pick: initialPick, zdrOnly: initialZdr, edits: asked }) => {
			let raw = initial;
			let pick: StoredPick = initialPick;
			let zdrOnly = initialZdr;
			const planned = (edit: SettingsEdit): (edits.ModelChange & Partial<edits.RecordPlan>) | RefusalCode => {
				const stored = parseRegistry(raw, entries);
				const list = () => servedList(optionsOf(raw, entries, seen), use, registryOf(stored, entries));
				switch (edit.kind) {
					case "pick":
						return edits.editPick(pick, use.name, list(), edit.key);
					case "effort":
						return edits.editEffort(pick, use.name, list(), edit.effort);
					case "shown":
						return edits.editShown(stored, entries, edit.key, edit.shown);
					case "add":
						return edits.addModel(stored, entries, edit.entry, edit.key);
					case "remove":
						return edits.removeModel(stored, entries, edit.entry, edit.key);
					case "zdrOnly":
						return edits.editZdrOnly(zdrOnly, edit.on);
					case "record":
						return edits.planRecord(
							stored,
							entries,
							edit.entry,
							edit.key,
							recordOf(edit.label, edit.toolPlus),
						);
				}
			};
			const steps = asked.map((edit) => {
				const change = planned(edit);
				if (typeof change === "string") return { refused: change };
				if (edit.kind === "record") {
					const held = { ...raw.records[edit.entry], [edit.key]: change.record };
					raw = { ...raw, records: { ...raw.records, [edit.entry]: held } };
				}
				raw = { ...raw, added: change.added ?? raw.added, hidden: change.hidden ?? raw.hidden };
				if (change.pick !== undefined) pick = { ...pick, key: change.pick.key };
				if (change.effort !== undefined) pick = { ...pick, effort: change.effort.effort };
				zdrOnly = change.zdrOnly ?? zdrOnly;
				return { change };
			});
			return { steps };
		},
	),
	/** Null: a test may start. */
	testRefusals: kind(
		z.object({
			raw: SettingsRaw,
			entry: z.string(),
			/** Null: not listed. */
			models: z.array(
				z
					.object({
						id: z.string(),
						curated: z.boolean(),
						tools: z.enum(["ok", "none", "noZdrHost"]),
						retestable: z.literal(true).exactOptional(),
					})
					.nullable(),
			),
			reaches: z.array(KeyReach),
		}),
		z.object({ models: z.array(SettingsRefusal.nullable()), reaches: z.array(SettingsRefusal.nullable()) }),
		({ raw, entry, models, reaches }) => {
			const registry = registryFor(parseRegistry(raw, [{ id: entry }]), entry);
			return {
				models: models.map((model) => testRefusal(model === null ? undefined : browsed(model), registry)),
				reaches: reaches.map(reachRefusal),
			};
		},
	),
	settingsText: kind(
		z.object({
			refusals: z.array(
				z.object({
					code: SettingsRefusal,
					about: z.object({
						provider: z.string().exactOptional(),
						field: z.enum(["key", "url"]).exactOptional(),
						list: z.string().exactOptional(),
					}),
				}),
			),
			views: z.array(z.object({ status: SettingsStatus, dataKept: z.literal(true).exactOptional() })),
		}),
		z.object({ refusals: z.array(z.string()), views: z.array(z.string()) }),
		({ refusals, views }) => ({
			refusals: refusals.map(({ code, about }) => refusalText(code, about)),
			views: views.map(statusText),
		}),
	),
};
