// Program-written lines a model reads.

import { shapeSet, z } from "../shape";

////////////////////////////////
//  Shapes

const block = {
	/** Of reminders sharing one, the newest alone stays. Never sent. */
	key: z.string().exactOptional(),
	/** The model acts on it before continuing. */
	act: z.literal(true).exactOptional(),
	/** The tool call that fits. */
	next: z.string().exactOptional(),
	/** One data line each. */
	lines: z.array(z.string()),
	/** Lines keep their spacing and empty lines. */
	verbatim: z.literal(true).exactOptional(),
};

/** What one block holds. */
export const Reminder = z.object(block);
export type Reminder = z.infer<typeof Reminder>;

/** `passing` sheds at a cold point. `lasting` stays and reaches a summary. */
export const StoredLifetime = z.enum(["passing", "lasting"]);
export type StoredLifetime = z.infer<typeof StoredLifetime>;

/** One kept with a message. */
export const StoredReminder = z.object({ ...block, lifetime: StoredLifetime });
export type StoredReminder = z.infer<typeof StoredReminder>;

/** Lines held at the top. */
export const PinnedItem = z.object({
	key: z.string(),
	lines: z.array(z.string()),
	/** A loaded skill's name. A compaction may drop such an item. */
	skill: z.string().exactOptional(),
});
export type PinnedItem = z.infer<typeof PinnedItem>;

export const reminderSet = shapeSet("reminder", {
	Reminder,
	StoredLifetime,
	StoredReminder,
	PinnedItem,
});
