// Unrecorded model question.

import type { Ids } from "@nyaaai/contract/id";
import type {
	AgentMode,
	AnswerSpec,
	ConversationOptions,
	LiveFrame,
	PromptSection,
	ToolListing,
	TurnResult,
} from "@nyaaai/contract/shapes/conversation";
import type { ModelUse } from "@nyaaai/contract/shapes/model";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type { Effort } from "@nyaaai/contract/shapes/step";
import type { Slots, Spend, Thread } from "@nyaaai/contract/shapes/thread";
import type { CallTag } from "@nyaaai/contract/shapes/usage";
import type { Scheduler } from "@nyaaai/contract/time";
import { emptyThread, knownEntries } from "../thread/entries";
import { added, spendOf } from "../thread/prune";
import { answerSchema } from "./answer";
import type { PromptParts, RequestSizer } from "./budget";
import { type ConversationEngine, type ConversationHost, open } from "./conversation";
import { systemOf } from "./front";

////////////////////////////////
//  Interfaces & Types

export interface AskDeps {
	engine: ConversationEngine;
	scheduler: Scheduler;
	ids: Ids;
	/** Sizes the question's requests; learns into it. */
	sizer?: RequestSizer;
}

/** Question host tools. */
export interface QuestionTools {
	listings: readonly ToolListing[];
	call: ConversationHost["call"];
	/** Optional run state. */
	state?: ConversationHost["state"];
	seen?: ConversationHost["seen"];
}

export interface Question {
	model: string;
	effort?: Effort;
	use: ModelUse;
	tag: CallTag;
	/** Sections after engine prompt. */
	system: PromptSection[];
	/** Engine sections precede these. */
	engine?: true;
	/** Notice on every request. */
	mode?: AgentMode;
	/** Mode skills stay pinned. */
	pinned?: readonly PinnedItem[];
	text: string;
	/** Optional tool host. */
	tools?: QuestionTools;
	/** Run step limit. */
	stepCap?: number;
	/** Run identifier. */
	runId?: string;
	/** Run slots. */
	slots?: Slots;
	answer?: AnswerSpec;
	deadlineMs?: number;
	signal?: AbortSignal;
	/** Resolves when the asker is at rest. Every request waits for it. */
	ready?: () => Promise<void>;
	/** Shown while it works. */
	live?: (frame: LiveFrame) => void;
}

export interface Asked {
	result: TurnResult;
	/** Conversation record. */
	thread: Thread;
	/** Last step text. */
	text: string;
	/** Billed requests, including failures. */
	spent?: Spend;
}

type Shaped = Pick<Question, "use" | "tag" | "system" | "engine" | "mode" | "pinned" | "tools" | "stepCap">;

////////////////////////////////
//  Constants

const NO_HOST: ConversationHost = {
	store: async () => {},
	seen: async () => {},
	state: async () => [],
	call: async () => {
		throw new Error("A question has no tools.");
	},
};

////////////////////////////////
//  Functions & Helpers

/** Tool-free questions skip cache. */
const optionsOf = ({ use, tag, system, engine, mode, pinned, tools, stepCap }: Shaped): ConversationOptions => ({
	use,
	tag,
	...(engine === true ? {} : { sections: [] }),
	rules: system,
	...(pinned === undefined ? {} : { pinned: [...pinned] }),
	...(mode === undefined ? {} : { mode }),
	tools: [...(tools?.listings ?? [])],
	...(stepCap === undefined ? {} : { stepCap }),
	...(tools === undefined ? { uncached: true as const } : {}),
});

function hostOf({ tools, live }: Pick<Question, "tools" | "live">): ConversationHost {
	return {
		...NO_HOST,
		...(tools === undefined ? {} : { call: tools.call }),
		...(tools?.state === undefined ? {} : { state: tools.state }),
		...(tools?.seen === undefined ? {} : { seen: tools.seen }),
		...(live === undefined ? {} : { live }),
	};
}

/** Last step answer. */
function lastText(thread: Thread): string {
	const step = knownEntries(thread).findLast((entry) => entry.kind === "step");
	if (step?.kind !== "step") return "";
	const texts = step.parts.flatMap((part) => (part.kind === "text" ? [part] : []));
	const final = texts.filter((part) => part.phase === "final_answer");
	return (final.length > 0 ? final : texts).map((part) => part.text).join("");
}

/** What a question's first request holds, as its run builds it. */
export function questionParts(question: Shaped & Pick<Question, "text" | "answer">): PromptParts {
	return {
		system: systemOf(optionsOf(question)),
		history: [{ role: "user", text: question.text }],
		...answerSchema(question.answer),
	};
}

/** Runs; tool errors throw. */
export async function ask(deps: AskDeps, question: Question): Promise<Asked> {
	const { model, effort, text, answer, deadlineMs, signal, ready, runId, slots } = question;
	const thread = emptyThread({ id: deps.ids.newId(), at: deps.scheduler.nowMs(), model, ...(effort && { effort }) });
	const talk = open({
		...deps,
		host: hostOf(question),
		thread,
		options: optionsOf(question),
		...(ready === undefined ? {} : { ready }),
	});
	const stop = () => talk.interrupt();
	signal?.addEventListener("abort", stop, { once: true });
	try {
		const sending = talk.send(
			{ text },
			{
				...(answer === undefined ? {} : { answer }),
				...(deadlineMs === undefined ? {} : { deadlineMs }),
				...(runId === undefined ? {} : { runId }),
				...(slots === undefined ? {} : { slots }),
			},
		);
		if (signal?.aborted) stop();
		const sent = await sending;
		if (!sent.ok) throw new Error(`The question was refused: ${sent.refusal}.`);
		const record = talk.current();
		const spent = record.entries.reduce((total, entry) => added(total, spendOf(entry)), record.pruned);
		return {
			result: sent.result,
			thread: record,
			text: lastText(record),
			...(spent === undefined ? {} : { spent }),
		};
	} finally {
		signal?.removeEventListener("abort", stop);
	}
}
