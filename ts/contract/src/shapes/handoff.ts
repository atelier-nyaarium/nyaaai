// A conversation handed from one backend to another.

import { shapeSet, z } from "../shape";

////////////////////////////////
//  Shapes

export const HandoffSource = z.object({
	/** Name shown to people. */
	cli: z.string(),
	sessionId: z.string().exactOptional(),
	version: z.string().exactOptional(),
	/** The transcript's path, when a file holds it. */
	path: z.string().exactOptional(),
});
export type HandoffSource = z.infer<typeof HandoffSource>;

export const HandoffEntry = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("message"),
		text: z.string(),
		time: z.string().exactOptional(),
		/** What sent it, when marked. */
		origin: z.string().exactOptional(),
	}),
	z.object({ kind: z.literal("answer"), text: z.string() }),
	z.object({
		kind: z.literal("call"),
		name: z.string(),
		/** JSON text; empty when left out for size. */
		input: z.string(),
		/** Empty when left out; absent when the call never finished. */
		result: z.string().exactOptional(),
		failed: z.literal(true).exactOptional(),
	}),
]);
export type HandoffEntry = z.infer<typeof HandoffEntry>;

export const Handoff = z.object({
	from: HandoffSource,
	/** The standing summary. */
	summary: z.string().exactOptional(),
	entries: z.array(HandoffEntry),
	/** Written by finished tool calls; shell changes are not listed. */
	files: z.array(z.string()),
	/** Entries dropped for size. */
	left: z.int().min(0),
	/** The last message has no closing answer. */
	unfinished: z.boolean(),
});
export type Handoff = z.infer<typeof Handoff>;

export const HandoffRefusal = z.enum(["no_conversation", "unreadable_rows"]);
export type HandoffRefusal = z.infer<typeof HandoffRefusal>;

export const HandoffRefused = z.object({
	ok: z.literal(false),
	reason: HandoffRefusal,
	detail: z.string(),
});
export type HandoffRefused = z.infer<typeof HandoffRefused>;

export const HandoffMade = z.object({
	ok: z.literal(true),
	handoff: Handoff,
});
export type HandoffMade = z.infer<typeof HandoffMade>;

export const handoffSet = shapeSet("handoff", {
	HandoffSource,
	HandoffEntry,
	Handoff,
	HandoffRefusal,
	HandoffRefused,
	HandoffMade,
});
