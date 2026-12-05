// A tool as its host holds it, and what a call to it came to.

import { shapeSet, z } from "../shape";
import { ToolListing } from "./conversation";
import { CallEffect, CallStatus, Slots } from "./thread";

////////////////////////////////
//  Shapes

/** A listing with what only its host reads. */
export const ToolDescriptor = ToolListing.extend({
	/** Names its mount. */
	source: z.string(),
	/** JSON Schema; a handler's value is checked against it. */
	outputSchema: z.record(z.string(), z.unknown()),
	/** Lands no write. */
	readOnly: z.literal(true).exactOptional(),
	/** The consumer's; read at its edge. */
	slots: Slots.exactOptional(),
});
export type ToolDescriptor = z.infer<typeof ToolDescriptor>;

export const ToolFailure = z.object({ code: z.string(), message: z.string(), fix: z.string() });
export type ToolFailure = z.infer<typeof ToolFailure>;

/** What a call came to, before the model's text is made. `status` decides; `ok` holds `value`, any other `error`. */
export const ToolOutcome = z.object({
	status: CallStatus,
	value: z.unknown().exactOptional(),
	error: ToolFailure.exactOptional(),
	/** On either arm. */
	effect: CallEffect.exactOptional(),
	/** Follows the value in the model's text. */
	note: z.string().exactOptional(),
	/** Why a landed write's value failed its schema. */
	issues: z.array(z.string()).exactOptional(),
	slots: Slots.exactOptional(),
});
export type ToolOutcome = z.infer<typeof ToolOutcome>;

export const toolSet = shapeSet("tool", { ToolDescriptor, ToolFailure, ToolOutcome });
