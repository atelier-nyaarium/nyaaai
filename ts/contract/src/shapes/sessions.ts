// Sessions of the agent CLIs.

import { shapeSet, z } from "../shape";
import { Handoff } from "./handoff";
import { CutRefusal } from "./sessionCut";

////////////////////////////////
//  Shapes

export const CliName = z.enum(["claude", "opencode", "copilot", "codex"]);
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

/** What a store's own record says of a session's load. */
export const StoreLoad = z.object({
	/** The last request's input, as the CLI counted it. */
	tokens: z.int().min(0).exactOptional(),
	model: z.string().exactOptional(),
	/** The CLI's own, for that model. */
	window: z.int().min(1).exactOptional(),
	/** Of the record since the last compaction. */
	bytes: z.int().min(0),
});
export type StoreLoad = z.infer<typeof StoreLoad>;

/** `estimate` is bytes over 4. */
export const LoadCount = z.enum(["cli", "estimate"]);
export type LoadCount = z.infer<typeof LoadCount>;

/** Whose a window is, in the order looked. */
export const LoadWindow = z.enum(["host", "cli", "table", "default"]);
export type LoadWindow = z.infer<typeof LoadWindow>;

/** A host's window for one model, by the id its CLI records. */
export const ModelWindow = z.object({ model: z.string(), window: z.int().min(1) });
export type ModelWindow = z.infer<typeof ModelWindow>;

/** What a session's last request put in its model's window. */
export const Load = z.object({
	tokens: z.int().min(0),
	counted: LoadCount,
	window: z.int().min(1),
	windowFrom: LoadWindow,
	model: z.string().exactOptional(),
});
export type Load = z.infer<typeof Load>;

export const SessionLoad = z.object({ ok: z.literal(true), cli: CliName, id: z.string(), ...Load.shape });
export type SessionLoad = z.infer<typeof SessionLoad>;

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
	StoreLoad,
	LoadCount,
	LoadWindow,
	ModelWindow,
	Load,
	SessionLoad,
});
