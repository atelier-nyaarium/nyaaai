// What changes a conversation record.

import { shapeSet, z } from "../shape";
import { HandoffSource } from "./handoff";
import { Notice } from "./health";
import { SkipReason } from "./provider";
import { StoredReminder } from "./reminder";
import {
	CallEffect,
	CallStatus,
	Coverage,
	CoveredStep,
	RunEnd,
	Slots,
	StepPart,
	StepProducer,
	StepTokens,
	Thread,
	TurnOutcome,
} from "./thread";
import { Cost } from "./usage";

////////////////////////////////
//  Shapes

/** A read attached again with its summary. */
export const RestoredRead = z.object({
	id: z.string(),
	callId: z.string(),
	tool: z.string(),
	arguments: z.string(),
	text: z.string(),
	isError: z.boolean(),
	effect: CallEffect.exactOptional(),
});
export type RestoredRead = z.infer<typeof RestoredRead>;

/** The first shown message a title was made on. */
export const TitleFence = z.object({ first: z.string() });
export type TitleFence = z.infer<typeof TitleFence>;

/** What holds a consumer's slots. */
export const SlotHolder = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("thread") }),
	z.object({ kind: z.literal("run"), id: z.string() }),
	/** A message or a rewind. */
	z.object({ kind: z.literal("entry"), id: z.string() }),
	z.object({ kind: z.literal("call"), runId: z.string(), stepId: z.string(), index: z.int().min(0) }),
]);
export type SlotHolder = z.infer<typeof SlotHolder>;

/** Each carries its own ids and times. */
export const ThreadEvent = z.discriminatedUnion("kind", [
	/** Accepted, bound to no run yet. Ends undo: rewound runs go, each cut becomes permanent. */
	z.object({
		kind: z.literal("message"),
		id: z.string(),
		at: z.number(),
		/** Made by the engine, not a person. */
		engine: z.literal(true).exactOptional(),
		text: z.string(),
		files: z.string().exactOptional(),
		reminders: z.array(StoredReminder).exactOptional(),
		slots: Slots.exactOptional(),
	}),
	z.object({
		kind: z.literal("messagePrepared"),
		message: z.string(),
		files: z.string().exactOptional(),
		reminders: z.array(StoredReminder).exactOptional(),
	}),
	/** Once. */
	z.object({ kind: z.literal("messageBound"), message: z.string(), runId: z.string(), startsRun: z.boolean() }),
	/** A joined message enters the run after step `after`. */
	z.object({ kind: z.literal("messageTaken"), message: z.string(), after: z.string().exactOptional() }),
	/** Before the run takes it. Removes the message. */
	z.object({ kind: z.literal("messageWithdrawn"), message: z.string() }),
	z.object({
		kind: z.literal("runStarted"),
		id: z.string(),
		at: z.number(),
		model: z.string().exactOptional(),
		effort: z.string().exactOptional(),
		source: HandoffSource.exactOptional(),
		slots: Slots.exactOptional(),
	}),
	z.object({ kind: z.literal("runLive"), runId: z.string(), at: z.number() }),
	z.object({ kind: z.literal("stopRequested"), runId: z.string(), at: z.number() }),
	z.object({ kind: z.literal("runSettled"), runId: z.string(), at: z.number(), end: RunEnd }),
	/** `id` is the step's. */
	z.object({
		kind: z.literal("stepEnded"),
		id: z.string(),
		runId: z.string(),
		at: z.number(),
		producer: StepProducer,
		parts: z.array(StepPart),
		finish: z.string().exactOptional(),
		tokens: StepTokens.exactOptional(),
		cost: Cost.exactOptional(),
		generation: z.string().exactOptional(),
	}),
	/** Settles one call, once; it may follow its run's settling. */
	z.object({
		kind: z.literal("toolResult"),
		runId: z.string(),
		stepId: z.string(),
		index: z.int().min(0),
		status: CallStatus,
		effect: CallEffect.exactOptional(),
		error: z.object({ code: z.string(), message: z.string(), fix: z.string() }).exactOptional(),
		/** What the model is told. */
		result: z.object({ text: z.string(), isError: z.boolean() }),
		slots: Slots.exactOptional(),
	}),
	/** Lands whole: the summary, its restored reads, the kept steps whose thoughts retire. */
	z.object({
		kind: z.literal("summary"),
		id: z.string(),
		runId: z.string().exactOptional(),
		at: z.number(),
		text: z.string(),
		covers: Coverage,
		after: z.string().exactOptional(),
		tokens: StepTokens.exactOptional(),
		cost: Cost.exactOptional(),
		dropped: z.array(z.string()).exactOptional(),
		restored: z.array(RestoredRead),
		retired: z.array(CoveredStep),
	}),
	z.object({
		kind: z.literal("rotation"),
		id: z.string(),
		runId: z.string(),
		at: z.number(),
		covers: Coverage,
		after: z.string().exactOptional(),
	}),
	/** Recorded before its request. */
	z.object({
		kind: z.literal("frontSent"),
		id: z.string(),
		runId: z.string(),
		at: z.number(),
		front: z.string(),
		fixed: z.string(),
		history: z.string(),
		lifetimeMs: z.number(),
	}),
	z.object({ kind: z.literal("thoughtsRetired"), runId: z.string(), steps: z.array(CoveredStep) }),
	z.object({
		kind: z.literal("usage"),
		id: z.string(),
		runId: z.string().exactOptional(),
		at: z.number(),
		tokens: StepTokens.exactOptional(),
		cost: Cost.exactOptional(),
		model: z.string().exactOptional(),
		finish: z.string().exactOptional(),
		provider: z.string().exactOptional(),
		generation: z.string().exactOptional(),
		purpose: z.enum(["title", "failed", "summary"]).exactOptional(),
	}),
	/** An `id` the record holds replaces that notice in place. */
	z.object({ kind: z.literal("notice"), id: z.string(), runId: z.string(), at: z.number(), notice: Notice }),
	z.object({
		kind: z.literal("skipped"),
		id: z.string(),
		runId: z.string(),
		at: z.number(),
		stepId: z.string().exactOptional(),
		entry: z.string(),
		label: z.string(),
		reason: SkipReason,
	}),
	z.object({
		kind: z.literal("turnEnd"),
		id: z.string(),
		runId: z.string(),
		at: z.number(),
		outcome: TurnOutcome,
		answer: z.unknown().exactOptional(),
		question: z.string().exactOptional(),
		issues: z.array(z.string()).exactOptional(),
		last: z.string().exactOptional(),
	}),
	z.object({
		kind: z.literal("rewind"),
		id: z.string(),
		at: z.number(),
		entry: z.string(),
		runs: z.array(z.string()),
		slots: Slots.exactOptional(),
	}),
	/** Removes the latest rewind. */
	z.object({ kind: z.literal("redo"), rewind: z.string() }),
	/** Removes a summary made between runs, until the next message. */
	z.object({ kind: z.literal("uncompact"), summary: z.string() }),
	/** Deletes the runs a summary covers. */
	z.object({ kind: z.literal("clear"), summary: z.string() }),
	/** A model's title needs its fence. */
	z.object({
		kind: z.literal("titled"),
		title: z.string(),
		by: z.enum(["person", "model"]),
		fence: TitleFence.exactOptional(),
	}),
	/** The next run's defaults; an absent `effort` clears it. */
	z.object({ kind: z.literal("configured"), model: z.string(), effort: z.string().exactOptional() }),
	/** A held id of the same owner and run replaces that entry's payload. */
	z.object({
		kind: z.literal("custom"),
		id: z.string(),
		runId: z.string().exactOptional(),
		at: z.number(),
		owner: z.string(),
		payload: z.unknown(),
	}),
	/** A consumer's data under one name. An absent `value` removes the name. */
	z.object({ kind: z.literal("slots"), on: SlotHolder, name: z.string(), value: z.unknown().exactOptional() }),
]);
export type ThreadEvent = z.infer<typeof ThreadEvent>;

/** Why an event changed nothing. */
export const ThreadRefusal = z.enum([
	"unknownRun",
	"settledRun",
	"knownRun",
	"unknownMessage",
	"boundMessage",
	"takenMessage",
	"unknownStep",
	"settledCall",
	"unknownEntry",
	"knownId",
	"notRewindable",
	"notRedoable",
	"stale",
	"damaged",
	/** Not an event's shape. */
	"malformed",
]);
export type ThreadRefusal = z.infer<typeof ThreadRefusal>;

/** A stored event that changed nothing on replay. `refusal` when `why` is `refused`. */
export const ReplaySkip = z.object({
	at: z.int().min(0),
	why: z.enum(["refused", "unknownKind", "malformed"]),
	refusal: ThreadRefusal.exactOptional(),
});
export type ReplaySkip = z.infer<typeof ReplaySkip>;

export const Replayed = z.object({ thread: Thread, skipped: z.array(ReplaySkip) });
export type Replayed = z.infer<typeof Replayed>;

export const threadEventSet = shapeSet("threadEvent", {
	RestoredRead,
	TitleFence,
	SlotHolder,
	ThreadEvent,
	ThreadRefusal,
	ReplaySkip,
	Replayed,
});
