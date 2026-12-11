// Conversation record shapes.

import { type Decoded, decode, preprocessed, shapeSet, z } from "../shape";
import { HandoffSource } from "./handoff";
import { Notice } from "./health";
import { ProviderKindName, ProviderPlan, SkipReason } from "./provider";
import { StoredReminder } from "./reminder";
import { TextPart, ThoughtPart } from "./step";
import { Cost } from "./usage";

////////////////////////////////
//  Shapes

/** A consumer's own data, keyed by its name. Copied, never read. */
export const Slots = z.record(z.string(), z.unknown());
export type Slots = z.infer<typeof Slots>;

export const StepTokens = z.object({
	input: z.number(),
	output: z.number(),
	cached: z.number().exactOptional(),
});
export type StepTokens = z.infer<typeof StepTokens>;

/** Who served a step. */
export const StepProducer = z.object({
	entry: z.string(),
	/** The entry's label when it served. */
	label: z.string(),
	kind: ProviderKindName,
	plan: ProviderPlan.exactOptional(),
	model: z.string(),
	host: z.string().exactOptional(),
});
export type StepProducer = z.infer<typeof StepProducer>;

/** What a call touched. `scope` partitions paths. */
export const CallEffect = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("read"),
		file: z.string(),
		from: z.number(),
		to: z.number(),
		whole: z.boolean().exactOptional(),
		/** `to` is the file's last line. */
		end: z.literal(true).exactOptional(),
		hash: z.string().exactOptional(),
		scope: z.string().exactOptional(),
	}),
	z.object({
		kind: z.literal("written"),
		files: z.array(z.string()),
		views: z.array(z.object({ file: z.string(), hash: z.string(), whole: z.boolean() })).exactOptional(),
		scope: z.string().exactOptional(),
	}),
	/** A read of no file range; the tool builds the key. */
	z.object({ kind: z.literal("resource"), key: z.string() }),
	/** A refusal waiting on the consumer; it reads the tags. */
	z.object({
		kind: z.literal("held"),
		file: z.string(),
		tags: z.array(z.string()),
		scope: z.string().exactOptional(),
	}),
]);
export type CallEffect = z.infer<typeof CallEffect>;

export const CallStatus = z.enum(["ok", "refused", "failed", "cancelled", "unknown"]);
export type CallStatus = z.infer<typeof CallStatus>;

/** A call with its outcome, once settled. */
export const StoredCall = z.object({
	kind: z.literal("call"),
	index: z.int().min(0),
	wireId: z.string().exactOptional(),
	tool: z.string(),
	arguments: z.string(),
	status: CallStatus.exactOptional(),
	effect: CallEffect.exactOptional(),
	error: z.object({ code: z.string(), message: z.string(), fix: z.string() }).exactOptional(),
	/** What the model was told. */
	result: z.object({ text: z.string(), isError: z.boolean() }).exactOptional(),
	slots: Slots.exactOptional(),
});
export type StoredCall = z.infer<typeof StoredCall>;

/** Emission order. */
export const StepPart = z.discriminatedUnion("kind", [TextPart, ThoughtPart, StoredCall]);
export type StepPart = z.infer<typeof StepPart>;

export const CoveredStep = z.object({ runId: z.string(), stepId: z.string() });
export type CoveredStep = z.infer<typeof CoveredStep>;

export const CoveredMessage = z.object({ runId: z.string(), messageId: z.string() });
export type CoveredMessage = z.infer<typeof CoveredMessage>;

/** What stays out of requests. Cumulative over the state it was planned on. */
export const Coverage = z.object({
	runs: z.array(z.string()),
	steps: z.array(CoveredStep),
	messages: z.array(CoveredMessage),
	/** A rewind of any of these voids the coverage. */
	affectedRuns: z.array(z.string()),
	/** Call keys whose results are left out. */
	elided: z.array(z.string()),
});
export type Coverage = z.infer<typeof Coverage>;

/** Tokens and cost, summed. */
export const Spend = z.object({ tokens: StepTokens.exactOptional(), cost: Cost.exactOptional() });
export type Spend = z.infer<typeof Spend>;

export const RunEnd = z.enum(["done", "stopped", "failed", "parked", "schemaFailed", "lost"]);
export type RunEnd = z.infer<typeof RunEnd>;

export const TurnOutcome = z.enum(["done", "stopped", "failed", "parked", "schemaFailed"]);
export type TurnOutcome = z.infer<typeof TurnOutcome>;

export const ThreadRun = z.object({
	id: z.string(),
	model: z.string().exactOptional(),
	effort: z.string().exactOptional(),
	startedAt: z.number(),
	liveAt: z.number().exactOptional(),
	stopRequestedAt: z.number().exactOptional(),
	settledAt: z.number().exactOptional(),
	end: RunEnd.exactOptional(),
	/** The thread a branch copied it from. */
	from: z.string().exactOptional(),
	/** The CLI session a reader took it from. */
	source: HandoffSource.exactOptional(),
	slots: Slots.exactOptional(),
});
export type ThreadRun = z.infer<typeof ThreadRun>;

/** A row of no run. */
const row = { id: z.string(), at: z.number() };

const head = { ...row, runId: z.string().exactOptional() };

const inRun = { ...head, runId: z.string() };

export const MessageEntry = z.object({
	kind: z.literal("message"),
	...head,
	/** Made by the engine, not a person. */
	engine: z.literal(true).exactOptional(),
	text: z.string(),
	/** Rendered attachments. */
	files: z.string().exactOptional(),
	reminders: z.array(StoredReminder).exactOptional(),
	/** Set when bound to its run; false joins a run in flight. */
	startsRun: z.boolean().exactOptional(),
	/** A joined message the run took; `after` is the last step before it. */
	taken: z.object({ after: z.string().exactOptional() }).exactOptional(),
	slots: Slots.exactOptional(),
});
export type MessageEntry = z.infer<typeof MessageEntry>;

/** A finished step; its `id` is the step's. */
export const StepEntry = z.object({
	kind: z.literal("step"),
	...inRun,
	producer: StepProducer,
	parts: z.array(StepPart),
	finish: z.string().exactOptional(),
	tokens: StepTokens.exactOptional(),
	cost: Cost.exactOptional(),
	generation: z.string().exactOptional(),
	/** Its thoughts never go back. */
	thoughtsRetired: z.literal(true).exactOptional(),
});
export type StepEntry = z.infer<typeof StepEntry>;

export const UsageEntry = z.object({
	kind: z.literal("usage"),
	...head,
	tokens: StepTokens.exactOptional(),
	cost: Cost.exactOptional(),
	model: z.string().exactOptional(),
	finish: z.string().exactOptional(),
	provider: z.string().exactOptional(),
	generation: z.string().exactOptional(),
	/** Absent for a step's own spend. */
	purpose: z.enum(["title", "failed", "summary"]).exactOptional(),
});
export type UsageEntry = z.infer<typeof UsageEntry>;

export const TurnEndEntry = z.object({
	kind: z.literal("turnEnd"),
	...inRun,
	outcome: TurnOutcome,
	/** The validated answer of a run with an answer schema. */
	answer: z.unknown().exactOptional(),
	/** What a parked run asks. */
	question: z.string().exactOptional(),
	/** Why the last answer failed its schema. */
	issues: z.array(z.string()).exactOptional(),
	/** That answer's text. */
	last: z.string().exactOptional(),
});
export type TurnEndEntry = z.infer<typeof TurnEndEntry>;

export const NoticeEntry = z.object({ kind: z.literal("notice"), ...inRun, notice: Notice });
export type NoticeEntry = z.infer<typeof NoticeEntry>;

export const SkippedEntry = z.object({
	kind: z.literal("skipped"),
	...inRun,
	/** Absent for summaries. */
	stepId: z.string().exactOptional(),
	entry: z.string(),
	label: z.string(),
	reason: SkipReason,
});
export type SkippedEntry = z.infer<typeof SkippedEntry>;

/** Folded older history. `after` is the head it was planned on; one without it starts over. */
export const SummaryEntry = z.object({
	kind: z.literal("summary"),
	...head,
	text: z.string(),
	covers: Coverage,
	after: z.string().exactOptional(),
	tokens: StepTokens.exactOptional(),
	cost: Cost.exactOptional(),
	/** Loaded skills it took out of the top. */
	dropped: z.array(z.string()).exactOptional(),
});
export type SummaryEntry = z.infer<typeof SummaryEntry>;

/** New coverage under the standing summary. */
export const RotationEntry = z.object({
	kind: z.literal("rotation"),
	...head,
	covers: Coverage,
	after: z.string().exactOptional(),
});
export type RotationEntry = z.infer<typeof RotationEntry>;

/** A read attached again after its summary. */
export const RestoredReadEntry = z.object({
	kind: z.literal("restoredRead"),
	...head,
	/** The summary's id. */
	summary: z.string(),
	callId: z.string(),
	tool: z.string(),
	arguments: z.string(),
	text: z.string(),
	isError: z.boolean(),
	effect: CallEffect.exactOptional(),
});
export type RestoredReadEntry = z.infer<typeof RestoredReadEntry>;

/** Stands until its redo removes it or the next message deletes its runs. */
export const RewindEntry = z.object({
	kind: z.literal("rewind"),
	...row,
	/** The message rewound to. */
	entry: z.string(),
	runs: z.array(z.string()),
	slots: Slots.exactOptional(),
});
export type RewindEntry = z.infer<typeof RewindEntry>;

/** Records fingerprints for the first request after a cold point. */
export const FrontSentEntry = z.object({
	kind: z.literal("frontSent"),
	...inRun,
	/** Fingerprint of the complete prefix. */
	front: z.string(),
	/** Fingerprint of model, route, cache, and answer schema. */
	fixed: z.string(),
	/** Fingerprint of history when sent. */
	history: z.string(),
	lifetimeMs: z.number(),
});
export type FrontSentEntry = z.infer<typeof FrontSentEntry>;

/** A consumer's own entry. */
export const CustomEntry = z.object({
	kind: z.literal("custom"),
	...head,
	owner: z.string(),
	payload: z.unknown(),
});
export type CustomEntry = z.infer<typeof CustomEntry>;

/** A known kind that failed its shape, as it was stored. */
export const DamagedEntry = z.object({
	kind: z.literal("damaged"),
	value: z.record(z.string(), z.unknown()),
});
export type DamagedEntry = z.infer<typeof DamagedEntry>;

export const KnownEntry = z.discriminatedUnion("kind", [
	MessageEntry,
	StepEntry,
	UsageEntry,
	TurnEndEntry,
	NoticeEntry,
	SkippedEntry,
	SummaryEntry,
	RotationEntry,
	RestoredReadEntry,
	RewindEntry,
	FrontSentEntry,
	CustomEntry,
	DamagedEntry,
]);
export type KnownEntry = z.infer<typeof KnownEntry>;

/** A kind this build does not know, as it was stored. */
export const RawEntry = z.record(z.string(), z.unknown());
export type RawEntry = z.infer<typeof RawEntry>;

////////////////////////////////
//  Constants

export const DAMAGED = "damaged";

export const KNOWN_KINDS: ReadonlySet<string> = new Set(KnownEntry.options.map((option) => option.shape.kind.value));

////////////////////////////////
//  Functions & Helpers

const isObject = (raw: unknown): raw is { kind?: unknown; value?: unknown } =>
	typeof raw === "object" && raw !== null && !Array.isArray(raw);

const decodesKnown = (raw: unknown): boolean => (decode(KnownEntry, raw) as Decoded<KnownEntry>).ok;

/** Wraps a known kind that fails its shape; unwraps one that decodes again. */
export function entryForm(raw: unknown): unknown {
	if (!isObject(raw) || typeof raw.kind !== "string" || !KNOWN_KINDS.has(raw.kind)) return raw;
	const { value } = raw;
	if (raw.kind === DAMAGED && isObject(value) && value.kind !== DAMAGED && decodesKnown(value)) return value;
	return decodesKnown(raw) ? raw : { kind: DAMAGED, value: raw };
}

////////////////////////////////
//  Shapes

/** After a decode, an entry of a known kind holds its shape. */
export const Entry = preprocessed("entryForm", entryForm, z.union([KnownEntry, RawEntry]));
export type Entry = z.infer<typeof Entry>;

export const Thread = z.object({
	version: z.literal(2),
	id: z.string(),
	title: z.string(),
	/** A person's title is never replaced by a model's. */
	titledBy: z.enum(["person", "model"]).exactOptional(),
	model: z.string().exactOptional(),
	effort: z.string().exactOptional(),
	createdAt: z.number(),
	lastActivity: z.number(),
	branchedFrom: z.object({ thread: z.string(), entry: z.string(), root: z.string() }).exactOptional(),
	convertedFrom: HandoffSource.exactOptional(),
	runs: z.array(ThreadRun),
	entries: z.array(Entry),
	/** What deleted rows cost. */
	pruned: Spend.exactOptional(),
	slots: Slots.exactOptional(),
});
export type Thread = z.infer<typeof Thread>;

export const threadSet = shapeSet("thread", {
	Slots,
	StepTokens,
	StepProducer,
	CallEffect,
	CallStatus,
	StoredCall,
	StepPart,
	CoveredStep,
	CoveredMessage,
	Coverage,
	Spend,
	RunEnd,
	TurnOutcome,
	ThreadRun,
	MessageEntry,
	StepEntry,
	UsageEntry,
	TurnEndEntry,
	NoticeEntry,
	SkippedEntry,
	SummaryEntry,
	RotationEntry,
	RestoredReadEntry,
	RewindEntry,
	FrontSentEntry,
	CustomEntry,
	DamagedEntry,
	KnownEntry,
	RawEntry,
	Entry,
	Thread,
});
