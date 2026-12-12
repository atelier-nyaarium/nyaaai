// Model test types.

import type { ToolAnswer, ToolCall, ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { ModelView, TestRecord } from "@nyaaai/contract/shapes/model";
import type { Check, TestView } from "@nyaaai/contract/shapes/settings";
import type { Scheduler } from "@nyaaai/contract/time";
import type { Incarnation } from "../provider/incarnation";
import type { KindDeps, ProviderKind, Tester } from "../provider/kind";
import type { Transport } from "../transport";
import type { Meter } from "../usage/meter";

////////////////////////////////
//  Interfaces & Types

/** Token-based cost estimate. */
export type TestState = Pick<TestView, "checks" | "current" | "spent" | "estimated">;

export type ModelTestResult =
	| { kind: "completed"; record: TestRecord }
	| { kind: "cancelled" }
	| { kind: "unavailable"; status: ModelView["status"] };

/** Conversation tool ports. */
export interface TalkTools {
	listings(): ToolListing[];
	call(call: ToolCall, signal: AbortSignal): Promise<ToolAnswer>;
}

/** Production-style test tools. */
export interface TesterTools {
	/** Fresh host; no run or grant. */
	tools(): TalkTools;
	/** Matched note tool name. */
	noteTool: string;
	/** Tool+ prompt's ratio name. */
	ratioTool: string;
}

export interface ModelTestDeps {
	/** Entry under test. */
	incarnation: Incarnation;
	/** Test codecs. */
	kind: ProviderKind;
	/** Entry route dependencies. */
	deps: KindDeps;
	transport: Pick<Transport, "stream" | "complete" | "getJson">;
	tester: Tester;
	tools: TesterTools;
	now(): number;
	newId(): string;
	log?(line: string): void;
	/** Retry and deadline scheduler. */
	scheduler: Scheduler;
	/** Test deadline overrides. */
	turnMs?: number;
	schemaMs?: number;
	/** Records billed requests. */
	meter?: Meter;
}

export interface ModelTestRun {
	/** Abort cancels, records nothing. */
	signal: AbortSignal;
	progress?(state: TestState): void;
	/** Partial runs are unsaved. */
	only?: readonly Check[];
	/** Runs per check. */
	runs?: number;
}
