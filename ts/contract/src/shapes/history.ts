// What a conversation record folds to.

import { shapeSet, z } from "../shape";
import { StoredReminder } from "./reminder";
import { TextPart, ThoughtPart } from "./step";
import { CallEffect, Coverage } from "./thread";

////////////////////////////////
//  Shapes

/** A call joined to its result. */
export const HistoryCall = z.object({
	kind: z.literal("call"),
	index: z.int().min(0),
	/** Absent when the provider gave none. */
	wireId: z.string().exactOptional(),
	tool: z.string(),
	arguments: z.string(),
	result: z.string(),
	isError: z.boolean(),
	/** It never finished; `result` stands in. */
	unsettled: z.literal(true).exactOptional(),
	effect: CallEffect.exactOptional(),
});
export type HistoryCall = z.infer<typeof HistoryCall>;

export const HistoryPart = z.discriminatedUnion("kind", [TextPart, ThoughtPart, HistoryCall]);
export type HistoryPart = z.infer<typeof HistoryPart>;

export const HistoryStep = z.object({
	id: z.string(),
	producer: z.object({ model: z.string(), host: z.string().exactOptional() }),
	parts: z.array(HistoryPart),
	/** Its thoughts never go back. */
	thoughtsRetired: z.literal(true).exactOptional(),
});
export type HistoryStep = z.infer<typeof HistoryStep>;

/** Messages at one place of a run. With neither field they lead it. */
export const HistoryMessages = z.object({
	/** The step they follow. */
	after: z.string().exactOptional(),
	/** They trail the run. */
	last: z.literal(true).exactOptional(),
	messages: z.array(
		z.object({
			id: z.string(),
			/** Made by the engine, not a person. */
			engine: z.literal(true).exactOptional(),
			text: z.string(),
			/** Rendered attachments. */
			files: z.string().exactOptional(),
			reminders: z.array(StoredReminder).exactOptional(),
		}),
	),
});
export type HistoryMessages = z.infer<typeof HistoryMessages>;
export type HistoryMessage = HistoryMessages["messages"][number];

export const HistoryRun = z.object({
	runId: z.string(),
	messages: z.array(HistoryMessages),
	steps: z.array(HistoryStep),
});
export type HistoryRun = z.infer<typeof HistoryRun>;

/** A read attached again after the standing summary. */
export const HistoryRead = z.object({
	id: z.string(),
	callId: z.string(),
	tool: z.string(),
	arguments: z.string(),
	text: z.string(),
	isError: z.boolean(),
	effect: CallEffect.exactOptional(),
});
export type HistoryRead = z.infer<typeof HistoryRead>;

export const History = z.object({
	runs: z.array(HistoryRun),
	summary: z.object({ id: z.string(), text: z.string() }).exactOptional(),
	covers: Coverage,
	restored: z.array(HistoryRead),
	/** The entry that last set the summary or the coverage. A planner's `after`. */
	head: z.string().exactOptional(),
});
export type History = z.infer<typeof History>;

/** A file the model has in view. */
export const VisibleFile = z.object({
	file: z.string(),
	scope: z.string().exactOptional(),
	whole: z.boolean(),
	hash: z.string().exactOptional(),
	/** Tags of the calls held on it, for the consumer. */
	held: z.array(z.string()).exactOptional(),
});
export type VisibleFile = z.infer<typeof VisibleFile>;

export const historySet = shapeSet("history", {
	HistoryCall,
	HistoryPart,
	HistoryStep,
	HistoryMessages,
	HistoryRun,
	HistoryRead,
	History,
	VisibleFile,
});
