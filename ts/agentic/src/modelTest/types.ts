// Model test result types.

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

/** `estimated`: some cost came from token counts. */
export type TestState = Pick<TestView, "checks" | "current" | "spent" | "estimated">;

export type ModelTestResult =
	| { kind: "completed"; record: TestRecord }
	| { kind: "cancelled" }
	| { kind: "unavailable"; status: ModelView["status"] };

/** A conversation's tools. */
export interface TalkTools {
	listings(): ToolListing[];
	call(call: ToolCall, signal: AbortSignal): Promise<ToolAnswer>;
}

/** The tester's tools, as production parses and refuses them. */
export interface TesterTools {
	/** Fresh per call; no run or grant. */
	tools(): TalkTools;
	/** The note tool's name, as the checks match it. */
	noteTool: string;
	/** The ratio tool's name, as the Tool+ prompt names it. */
	ratioTool: string;
}

export interface ModelTestDeps {
	/** The entry tested on; its steps' producer. */
	incarnation: Incarnation;
	/** Its codecs serve the test. */
	kind: ProviderKind;
	/** What the entry's route was made with. */
	deps: KindDeps;
	transport: Pick<Transport, "stream" | "complete" | "getJson">;
	tester: Tester;
	tools: TesterTools;
	now(): number;
	newId(): string;
	log?(line: string): void;
	/** Retry waits and every deadline. */
	scheduler: Scheduler;
	/** Deadlines; tests shorten them. */
	turnMs?: number;
	schemaMs?: number;
	/** Records each request for the Usage section. */
	meter?: Meter;
}

export interface ModelTestRun {
	/** Aborting ends the run as cancelled; nothing is recorded. */
	signal: AbortSignal;
	progress?(state: TestState): void;
	/** Marks partial checks; do not store these records. */
	only?: readonly Check[];
	/** Runs per check. */
	runs?: number;
}
