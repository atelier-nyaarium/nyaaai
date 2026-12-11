// Sessions of the agent CLIs.

import { shapeSet, z } from "../shape";
import { Handoff } from "./handoff";
import { CutRefusal } from "./sessionCut";

////////////////////////////////
//  Shapes

export const CliName = z.enum(["claude", "opencode", "copilot"]);
export type CliName = z.infer<typeof CliName>;

export const InstalledCli = z.object({
	cli: CliName,
	program: z.string(),
	version: z.string().exactOptional(),
	/** Sessions can be written for it. */
	proven: z.boolean(),
});
export type InstalledCli = z.infer<typeof InstalledCli>;

export const SessionInfo = z.object({
	cli: CliName,
	id: z.string(),
	/** Where it opens. */
	folder: z.string().exactOptional(),
	title: z.string().exactOptional(),
	/** Unix milliseconds. */
	updatedAt: z.int(),
});
export type SessionInfo = z.infer<typeof SessionInfo>;

/** Run as it stands; no shell text. */
export const Command = z.object({
	program: z.string(),
	args: z.array(z.string()),
	cwd: z.string(),
});
export type Command = z.infer<typeof Command>;

export const SessionRead = z.object({
	ok: z.literal(true),
	handoff: Handoff,
	/** Where the session ran. */
	folder: z.string().exactOptional(),
});
export type SessionRead = z.infer<typeof SessionRead>;

export const SessionWritten = z.object({
	ok: z.literal(true),
	cli: CliName,
	id: z.string(),
	folder: z.string(),
	open: Command,
});
export type SessionWritten = z.infer<typeof SessionWritten>;

export const SessionMessage = z.object({
	id: z.string(),
	/** Its start. */
	text: z.string(),
	time: z.string().exactOptional(),
});
export type SessionMessage = z.infer<typeof SessionMessage>;

export const SessionRefusal = z.enum([
	"not_found",
	"damaged",
	"no_conversation",
	"not_installed",
	"unproven_version",
	"no_known_place",
	"bad_model",
	"cli_refused",
	"cannot_compact",
	"not_supported",
	"cancelled",
	"failed",
]);
export type SessionRefusal = z.infer<typeof SessionRefusal>;

export const SessionRefused = z.object({
	ok: z.literal(false),
	reason: SessionRefusal,
	detail: z.string(),
	/** Why it cannot compact. */
	cut: CutRefusal.exactOptional(),
	/** Read, but not written. */
	handoff: Handoff.exactOptional(),
});
export type SessionRefused = z.infer<typeof SessionRefused>;

/** Command `sessions.move`. The caller closes the session first. */
export const MoveCommand = z.object({
	cli: CliName,
	id: z.string(),
	folder: z.string(),
});
export type MoveCommand = z.infer<typeof MoveCommand>;

export const MoveOutcome = z.union([SessionWritten, SessionRefused]);
export type MoveOutcome = z.infer<typeof MoveOutcome>;

export const sessionsSet = shapeSet("sessions", {
	CliName,
	InstalledCli,
	SessionInfo,
	Command,
	SessionRead,
	SessionWritten,
	SessionMessage,
	SessionRefusal,
	SessionRefused,
	MoveCommand,
	MoveOutcome,
});
