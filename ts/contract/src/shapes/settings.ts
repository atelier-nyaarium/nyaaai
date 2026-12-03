// Settings screen data, and the messages between a page and its host.

import { shapeSet, z } from "../shape";
import { BrowseDetail, BrowseModel, ModelView, Price, TestRecord, Via } from "./model";
import { EntryFields, KindLine, ProviderView } from "./provider";
import { Effort } from "./step";
import { UsageAsk, UsageView } from "./usage";

////////////////////////////////
//  Codes

/** Every refusal of a settings edit or a model test. */
export const RefusalCode = z.enum([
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
export type RefusalCode = z.infer<typeof RefusalCode>;

/** Why a request has no answer. The host logs an `error`. */
export const FailureCode = z.enum(["cancelled", "error", "malformed", "unsupported"]);
export type FailureCode = z.infer<typeof FailureCode>;

////////////////////////////////
//  Models

export const ModelPick = z.object({
	/** Absent when nothing can serve it. */
	picked: z.string().exactOptional(),
	/** The stored key is not on the list. */
	marked: z.boolean(),
	/** Effort sent, if any. */
	effort: Effort.exactOptional(),
});
export type ModelPick = z.infer<typeof ModelPick>;

export const ModelOption = z.object({
	key: z.string(),
	label: z.string(),
	via: Via,
	/** Price, context and provider. */
	facts: z.string(),
	/** Lowest first. */
	efforts: z.array(Effort),
});
export type ModelOption = z.infer<typeof ModelOption>;

/** One use's list and pick. */
export const UseView = z.object({
	/** The use's name. */
	use: z.string(),
	options: z.array(ModelOption),
	pick: ModelPick,
});
export type UseView = z.infer<typeof UseView>;

export const TableRow = z.object({
	key: z.string(),
	display: z.string(),
	label: z.string(),
	via: Via.exactOptional(),
	/** The entry whose test added it. */
	addedBy: z.string().exactOptional(),
	/** Its family is not hidden. */
	shown: z.boolean(),
	status: ModelView.shape.status,
	/** Why it may not serve. */
	warning: z.string().exactOptional(),
	context: z.number().exactOptional(),
	/** USD per million tokens, low and high. */
	prompt: Price.shape.prompt.exactOptional(),
	completion: Price.shape.completion.exactOptional(),
	/** Unknown is false. */
	tools: z.boolean(),
	schema: z.boolean(),
	reasoning: z.boolean(),
	cache: TestRecord.shape.cache,
});
export type TableRow = z.infer<typeof TableRow>;

export const TableGroup = z.object({
	/** Absent for hosted models. */
	entry: z.string().exactOptional(),
	label: z.string(),
	rows: z.array(TableRow),
});
export type TableGroup = z.infer<typeof TableGroup>;

/** What the served models give a screen. */
export const ModelsView = z.object({ uses: z.array(UseView), table: z.array(TableGroup) });
export type ModelsView = z.infer<typeof ModelsView>;

////////////////////////////////
//  Tests

export const Check = z.enum(["toolPlus", "recovery", "reasoning", "schema", "cache"]);
export type Check = z.infer<typeof Check>;

/** A passed model is added. */
export const TestVerdict = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("passed") }),
	z.object({ kind: z.literal("failed"), gate: z.enum(["toolPlus", "recovery", "reasoning"]) }),
]);
export type TestVerdict = z.infer<typeof TestVerdict>;

export const RecordView = TestRecord.pick({ checks: true, cache: true, cost: true, date: true }).extend({
	verdict: TestVerdict,
	/** Still added. */
	added: z.boolean(),
	estimated: z.boolean(),
});
export type RecordView = z.infer<typeof RecordView>;

export const CheckState = z.object({
	/** Runs finished. */
	done: z.int().min(0),
	passed: z.int().min(0),
	/** Set when the check ends. */
	verdict: z.enum(["pass", "fail", "n/a"]).exactOptional(),
});
export type CheckState = z.infer<typeof CheckState>;

export const TestOutcome = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("tested"), verdict: TestVerdict }),
	z.object({ kind: z.literal("cancelled") }),
	/** The model stopped being served. */
	z.object({ kind: z.literal("unavailable"), status: ModelView.shape.status }),
	z.object({ kind: z.literal("refused"), code: RefusalCode }),
	/** The host logs why. */
	z.object({ kind: z.literal("error") }),
]);
export type TestOutcome = z.infer<typeof TestOutcome>;

/** The running or last test. */
export const TestView = z.object({
	entry: z.string(),
	/** The row key. */
	model: z.string(),
	label: z.string(),
	checks: z.object({
		toolPlus: CheckState,
		recovery: CheckState,
		reasoning: CheckState,
		schema: CheckState,
		cache: CheckState,
	}),
	current: Check.exactOptional(),
	/** USD so far. */
	spent: z.number(),
	estimated: z.boolean(),
	free: z.literal(true).exactOptional(),
	/** Absent while it runs. */
	outcome: TestOutcome.exactOptional(),
});
export type TestView = z.infer<typeof TestView>;

////////////////////////////////
//  Snapshot

export const SettingsSnapshot = z.object({
	/** Priority order. */
	providers: z.array(ProviderView),
	kinds: z.array(KindLine),
	/** Null until the models load. */
	models: ModelsView.nullable(),
	/** By entry, then row key. */
	records: z.record(z.string(), z.record(z.string(), RecordView)),
	zdrOnly: z.boolean(),
	test: TestView.nullable(),
});
export type SettingsSnapshot = z.infer<typeof SettingsSnapshot>;

////////////////////////////////
//  Messages

const id = z.string().min(1);

/** What an add gives. */
export const AddFields = EntryFields.pick({ kind: true, plan: true, label: true, url: true }).extend({
	secret: z.string().exactOptional(),
});
export type AddFields = z.infer<typeof AddFields>;

/** Page to host. `entry` is a provider's id, `model` a row key. */
export const PageMessage = z.discriminatedUnion("type", [
	z.object({ type: z.literal("hello"), version: z.string() }),
	/** Cancels the request of that id. */
	z.object({ type: z.literal("cancel"), id }),

	z.object({ type: z.literal("addProvider"), id, fields: AddFields }),
	z.object({ type: z.literal("editUrl"), id, entry: z.string(), url: z.string() }),
	z.object({ type: z.literal("editKey"), id, entry: z.string(), secret: z.string() }),
	z.object({ type: z.literal("extraUsage"), id, entry: z.string(), on: z.boolean() }),
	z.object({ type: z.literal("removeProvider"), id, entry: z.string() }),
	/** Ids as the person saw them. */
	z.object({ type: z.literal("reorderProviders"), id, entries: z.array(z.string()) }),
	/** Opens the provider's balance page. */
	z.object({ type: z.literal("balance"), id, entry: z.string() }),
	z.object({ type: z.literal("exportProviders"), id }),
	z.object({ type: z.literal("importProviders"), id, file: z.string() }),

	/** No entry: the first that lists models. */
	z.object({ type: z.literal("browse"), id, entry: z.string().exactOptional() }),
	z.object({ type: z.literal("detail"), id, entry: z.string(), model: z.string() }),
	/** Answered once it starts. */
	z.object({ type: z.literal("test"), id, entry: z.string(), model: z.string() }),
	z.object({ type: z.literal("cancelTest"), id }),
	z.object({ type: z.literal("clearTest"), id }),

	z.object({ type: z.literal("usage"), id, ask: UsageAsk }),

	z.object({ type: z.literal("pick"), id, use: z.string(), model: z.string() }),
	z.object({ type: z.literal("effort"), id, use: z.string(), effort: Effort }),
	z.object({ type: z.literal("addModel"), id, entry: z.string(), model: z.string() }),
	z.object({ type: z.literal("removeModel"), id, entry: z.string(), model: z.string() }),
	z.object({ type: z.literal("showModel"), id, model: z.string(), shown: z.boolean() }),
	z.object({ type: z.literal("zdrOnly"), id, on: z.boolean() }),
]);
export type PageMessage = z.infer<typeof PageMessage>;

/** Host to page. A read's answer has the read's type. */
export const HostMessage = z.discriminatedUnion("type", [
	z.object({ type: z.literal("hello"), version: z.string() }),
	z.object({ type: z.literal("snapshot"), snapshot: SettingsSnapshot }),

	/** The edit is saved. */
	z.object({ type: z.literal("done"), id }),
	z.object({ type: z.literal("refused"), id, code: RefusalCode }),
	z.object({ type: z.literal("failed"), id, code: FailureCode }),

	z.object({ type: z.literal("exportProviders"), id, file: z.string() }),
	z.object({ type: z.literal("browse"), id, entry: z.string(), models: z.array(BrowseModel) }),
	z.object({ type: z.literal("detail"), id, detail: BrowseDetail }),
	z.object({ type: z.literal("usage"), id, usage: UsageView }),
]);
export type HostMessage = z.infer<typeof HostMessage>;

export const settingsSet = shapeSet("settings", {
	RefusalCode,
	FailureCode,
	ModelPick,
	ModelOption,
	UseView,
	TableRow,
	TableGroup,
	ModelsView,
	Check,
	TestVerdict,
	RecordView,
	CheckState,
	TestOutcome,
	TestView,
	SettingsSnapshot,
	AddFields,
	PageMessage,
	HostMessage,
});
