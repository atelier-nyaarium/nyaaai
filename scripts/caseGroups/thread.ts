import { applyEvent } from "@nyaaai/agentic/thread/apply";
import { z } from "@nyaaai/contract/shape";
import { Thread } from "@nyaaai/contract/shapes/thread";
import { ThreadEvent, ThreadRefusal } from "@nyaaai/contract/shapes/threadEvent";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { threadCases } from "../caseSources/thread";
import { EMPTY } from "../caseSources/threadKit";

////////////////////////////////
//  Shapes

/** Absent starts from an empty thread `t1`. */
const Start = { thread: Thread.exactOptional() };

export const ThreadRefused = z.object({ at: z.int().min(0), refusal: ThreadRefusal });
export type ThreadRefused = z.infer<typeof ThreadRefused>;

////////////////////////////////
//  Group

export const thread = caseGroup("thread", {
	kinds: {
		/** Each event in turn. A refused one changes nothing and is listed by its place. */
		apply: kind(
			z.object({ ...Start, events: z.array(ThreadEvent) }),
			z.object({ thread: Thread, refused: z.array(ThreadRefused) }),
			(input) => {
				const refused: ThreadRefused[] = [];
				let held = input.thread ?? EMPTY;
				for (const [at, event] of input.events.entries()) {
					const next = applyEvent(held, event);
					if (typeof next === "string") refused.push({ at, refusal: next });
					else held = next;
				}
				return { thread: held, refused };
			},
		),
	},
	sources: casesFor("thread", threadCases),
});
