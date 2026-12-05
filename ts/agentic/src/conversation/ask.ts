// One question to a model, with no record kept and no tools.

import type { Ids } from "@nyaaai/contract/id";
import type { AnswerSpec, LiveFrame, PromptSection, TurnResult } from "@nyaaai/contract/shapes/conversation";
import type { ModelUse } from "@nyaaai/contract/shapes/model";
import type { Effort } from "@nyaaai/contract/shapes/step";
import type { Thread } from "@nyaaai/contract/shapes/thread";
import type { CallTag } from "@nyaaai/contract/shapes/usage";
import type { Scheduler } from "@nyaaai/contract/time";
import { emptyThread } from "../thread/entries";
import type { TokenEstimator } from "./budget";
import { type ConversationEngine, type ConversationHost, open } from "./conversation";

////////////////////////////////
//  Interfaces & Types

export interface AskDeps {
	engine: ConversationEngine;
	scheduler: Scheduler;
	ids: Ids;
	/** Sizes the question's requests; learns into it. */
	estimator?: TokenEstimator;
}

export interface Question {
	model: string;
	effort?: Effort;
	use: ModelUse;
	tag: CallTag;
	/** The whole system prompt. */
	system: PromptSection[];
	text: string;
	answer?: AnswerSpec;
	deadlineMs?: number;
	signal?: AbortSignal;
	/** Resolves when the asker is at rest. Every request waits for it. */
	ready?: () => Promise<void>;
	/** Shown while it works. */
	live?: (frame: LiveFrame) => void;
}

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

/** How it ended, and the record, which holds what every attempt cost. */
export async function ask(deps: AskDeps, question: Question): Promise<{ result: TurnResult; thread: Thread }> {
	const { model, effort, use, tag, system, text, answer, deadlineMs, signal, ready, live } = question;
	const thread = emptyThread({ id: deps.ids.newId(), at: deps.scheduler.nowMs(), model, ...(effort && { effort }) });
	const talk = open({
		...deps,
		host: live === undefined ? NO_HOST : { ...NO_HOST, live },
		thread,
		options: { use, tag, sections: [], rules: system, tools: [], uncached: true },
		...(ready === undefined ? {} : { ready }),
	});
	const stop = () => talk.interrupt();
	signal?.addEventListener("abort", stop, { once: true });
	try {
		const sending = talk.send(
			{ text },
			{ ...(answer === undefined ? {} : { answer }), ...(deadlineMs === undefined ? {} : { deadlineMs }) },
		);
		if (signal?.aborted) stop();
		const sent = await sending;
		if (!sent.ok) throw new Error(`The question was refused: ${sent.refusal}.`);
		return { result: sent.result, thread: talk.current() };
	} finally {
		signal?.removeEventListener("abort", stop);
	}
}
