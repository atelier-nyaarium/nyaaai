// A conversation's run: what a host gives it, what it asks the host, and what it shows while working.

import { z } from "zod";
import { shapeSet } from "../shape";
import { ErrorStatus, GateWaiting } from "./health";
import { VisibleFile } from "./history";
import { ModelUse } from "./model";
import { PinnedItem, StoredReminder } from "./reminder";
import { Effort } from "./step";
import { CallEffect, CallStatus, Slots, StepPart, StepProducer, TurnOutcome } from "./thread";
import { ThreadEvent } from "./threadEvent";
import { CallTag } from "./usage";

////////////////////////////////
//  Shapes

/** A tool as the model is shown it, and what the loop reads of it. */
export const ToolListing = z.object({
	name: z.string(),
	description: z.string(),
	/** JSON Schema; a call's input is checked against it. */
	inputSchema: z.record(z.string(), z.unknown()),
	/** Runs beside the calls around it. */
	concurrent: z.literal(true).exactOptional(),
	/** A call ends the run to ask a person; the host is not asked to run it. */
	parks: z.literal(true).exactOptional(),
	/** A read the engine may run again after a compaction. */
	restores: z.literal(true).exactOptional(),
	/** A read the engine runs again after every compaction. */
	pinned: z.literal(true).exactOptional(),
	/** The engine answers a call with the live tool list. */
	searches: z.literal(true).exactOptional(),
	/** A call makes the next request take the live tool list; the engine answers it. */
	reloads: z.literal(true).exactOptional(),
});
export type ToolListing = z.infer<typeof ToolListing>;

/** A titled block of the system prompt. */
export const PromptSection = z.object({ title: z.string(), body: z.string() });
export type PromptSection = z.infer<typeof PromptSection>;

/** What an agent works as for its thread's life. */
export const AgentMode = z.object({
	name: z.string(),
	/** Its notice, sent with every request. None sends no notice. */
	lines: z.array(z.string()),
	/** Its skills, first in the top. */
	kept: z.array(PinnedItem),
});
export type AgentMode = z.infer<typeof AgentMode>;

export const ConversationOptions = z.object({
	use: ModelUse,
	tag: CallTag,
	/** In place of the engine's own sections. */
	sections: z.array(PromptSection).exactOptional(),
	/** The consumer's, after the sections. */
	rules: z.array(PromptSection),
	/** Pinned after rules. */
	pinned: z.array(PinnedItem).exactOptional(),
	/** Engine pins the legend for host reminders. */
	reminders: z.literal(true).exactOptional(),
	mode: AgentMode.exactOptional(),
	tools: z.array(ToolListing),
	/** Steps a run may take; none when absent. */
	stepCap: z.int().min(1).exactOptional(),
	/** Its requests write no prompt cache. */
	uncached: z.literal(true).exactOptional(),
});
export type ConversationOptions = z.infer<typeof ConversationOptions>;

/** The shape a run's final answer must hold. */
export const AnswerSpec = z.object({
	name: z.string(),
	/** JSON Schema. */
	schema: z.record(z.string(), z.unknown()),
});
export type AnswerSpec = z.infer<typeof AnswerSpec>;

export const MessageInput = z.object({
	/** Named by the host; made when absent. */
	id: z.string().exactOptional(),
	text: z.string(),
	/** Rendered attachments. */
	files: z.string().exactOptional(),
	reminders: z.array(StoredReminder).exactOptional(),
	slots: Slots.exactOptional(),
});
export type MessageInput = z.infer<typeof MessageInput>;

/** A call the host runs. `id` names it for a cancel. */
export const ToolCall = z.object({
	id: z.string(),
	runId: z.string(),
	stepId: z.string(),
	index: z.int().min(0),
	tool: z.string(),
	/** Parsed; the host checks it against the tool's schema. */
	input: z.unknown(),
	/** A read run again after a compaction; no step asked for it. */
	restores: z.literal(true).exactOptional(),
	/** Characters its answer may fill; a longer one is stored cut. */
	room: z.int().min(0).exactOptional(),
	/** Fingerprint of the tool as the caller was shown it. A host refuses one that differs. */
	shape: z.string().exactOptional(),
});
export type ToolCall = z.infer<typeof ToolCall>;

/** What a call came to: a `toolResult` event less its place. */
export const ToolAnswer = z.object({
	status: CallStatus,
	effect: CallEffect.exactOptional(),
	error: z.object({ code: z.string(), message: z.string(), fix: z.string() }).exactOptional(),
	/** What the model is told. */
	result: z.object({ text: z.string(), isError: z.boolean() }),
	slots: Slots.exactOptional(),
});
export type ToolAnswer = z.infer<typeof ToolAnswer>;

/** The model a compaction is made with. */
export const CompactionModel = z.object({ model: z.string(), effort: Effort.exactOptional() });
export type CompactionModel = z.infer<typeof CompactionModel>;

/** What a conversation asks its host; each waits for the answer. */
export const HostRequest = z.discriminatedUnion("kind", [
	/** Answered once stored. */
	z.object({ kind: z.literal("event"), event: ThreadEvent }),
	/** Before each step; answers the state note, or null. */
	z.object({ kind: z.literal("state"), runId: z.string() }),
	/** Answers a `ToolAnswer`. */
	z.object({ kind: z.literal("tool"), call: ToolCall }),
	/** The files the next request has in view. */
	z.object({ kind: z.literal("seen"), runId: z.string(), files: z.array(VisibleFile) }),
	/** Answers a `CompactionModel`, or null. */
	z.object({ kind: z.literal("compactor") }),
]);
export type HostRequest = z.infer<typeof HostRequest>;

/** Shown while a run works; none is stored. */
export const LiveFrame = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("stepStarted"), runId: z.string(), stepId: z.string(), model: z.string() }),
	z.object({
		kind: z.literal("stepSnapshot"),
		runId: z.string(),
		stepId: z.string(),
		/** 1-based. */
		attempt: z.int().min(1),
		producer: StepProducer,
		parts: z.array(StepPart),
	}),
	/** A failed attempt's partial output is void. */
	z.object({ kind: z.literal("attemptReset"), runId: z.string(), stepId: z.string(), attempt: z.int().min(1) }),
	z.object({
		kind: z.literal("retry"),
		runId: z.string(),
		attempt: z.int().min(1),
		waitMs: z.number(),
		status: ErrorStatus,
	}),
	/** The request waits on a provider's gate. */
	z.object({ kind: z.literal("held"), runId: z.string(), waiting: GateWaiting }),
	z.object({ kind: z.literal("released"), runId: z.string() }),
	/** The host may drop this call's answer. */
	z.object({ kind: z.literal("toolCancelled"), id: z.string() }),
]);
export type LiveFrame = z.infer<typeof LiveFrame>;

/** Who stopped a run. */
export const StopReason = z.enum(["person", "deadline", "stepCap"]);
export type StopReason = z.infer<typeof StopReason>;

export const TurnResult = z.object({
	runId: z.string(),
	outcome: TurnOutcome,
	/** The last step's finish, when done. */
	finish: z.string().exactOptional(),
	/** When stopped. */
	stopped: StopReason.exactOptional(),
	/** The checked answer, of a run with an answer schema. */
	answer: z.unknown().exactOptional(),
	/** What a parked run asks. */
	question: z.string().exactOptional(),
	/** Why the last answer failed its schema. */
	issues: z.array(z.string()).exactOptional(),
	/** That answer's text. */
	last: z.string().exactOptional(),
});
export type TurnResult = z.infer<typeof TurnResult>;

export const ConversationRefusal = z.enum([
	/** A run is working. */
	"busy",
	/** No run is working, or it takes no more messages. */
	"noRun",
	/** The message is taken, withdrawn or unknown. */
	"taken",
	/** The record holds nothing this applies to. */
	"nothing",
	/** No compaction model is set. */
	"noModel",
	/** A person stopped it. */
	"stopped",
	/** The summary could not be made. */
	"failed",
]);
export type ConversationRefusal = z.infer<typeof ConversationRefusal>;

export const conversationSet = shapeSet("conversation", {
	ToolListing,
	PromptSection,
	AgentMode,
	ConversationOptions,
	AnswerSpec,
	MessageInput,
	ToolCall,
	ToolAnswer,
	CompactionModel,
	HostRequest,
	LiveFrame,
	StopReason,
	TurnResult,
	ConversationRefusal,
});
