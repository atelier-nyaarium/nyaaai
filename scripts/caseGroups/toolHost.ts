import { shapeOf } from "@nyaaai/agentic/conversation/tools";
import { ToolHost } from "@nyaaai/agentic/tools/host";
import { rendered } from "@nyaaai/agentic/tools/render";
import { type Scripted as ScriptedRan, scriptedTool } from "@nyaaai/agentic/tools/scripted";
import type { Envelope, HostPorts, Next, Resolved, Tool } from "@nyaaai/agentic/tools/tool";
import type { Json } from "@nyaaai/contract/schemaExport";
import { z } from "@nyaaai/contract/shape";
import { ToolListing } from "@nyaaai/contract/shapes/conversation";
import { CallEffect, Slots } from "@nyaaai/contract/shapes/thread";
import { ToolDescriptor, ToolFailure, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { dumped, plant, type TreeEntry } from "@nyaaai/testkit/tree";
import { toolHostCases } from "../caseSources/toolHost";

////////////////////////////////
//  Interfaces & Types

/** A call that plants its entries first. */
export interface PackCall {
	tool: string;
	input: unknown;
	/** Names the call's owner. Default `case`. */
	caller?: string;
	room?: number;
	plant?: TreeEntry[];
	/** Aborts the call's signal after this many milliseconds. */
	cancelAfterMs?: number;
}

////////////////////////////////
//  Shapes

/** A handler's answer to one call. */
const ToolHostScripted = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("value"),
		value: z.unknown(),
		effect: CallEffect.exactOptional(),
		note: z.string().exactOptional(),
		slots: Slots.exactOptional(),
	}),
	z.object({
		kind: z.literal("failure"),
		error: ToolFailure,
		effect: CallEffect.exactOptional(),
		slots: Slots.exactOptional(),
	}),
	/** A crash. */
	z.object({ kind: z.literal("throw"), message: z.string() }),
]);
type ToolHostScripted = z.infer<typeof ToolHostScripted>;

const ToolHostTool = z.object({
	listing: ToolListing,
	outputSchema: z.record(z.string(), z.unknown()),
	readOnly: z.literal(true).exactOptional(),
	/** Each refuses an input object that holds its key. */
	rules: z.array(z.object({ message: z.string(), key: z.string() })).exactOptional(),
	/** In call order. */
	answers: z.array(ToolHostScripted),
});

const ToolHostMount = z.object({
	source: z.string(),
	tools: z.array(ToolHostTool),
	answered: z.array(ToolListing),
	readOnly: z.literal(true).exactOptional(),
});

/** What the wrapper does with `next`. */
const ToolHostAround = z.discriminatedUnion("kind", [
	/** Starts it this many times together, with this input or the admitted one; answers the last. */
	z.object({ kind: z.literal("next"), times: z.int().min(1), input: z.unknown().exactOptional() }),
	/** Runs it once, then answers this in its place. */
	z.object({ kind: z.literal("replace"), outcome: ToolOutcome }),
	/** Throws, after starting it when `next` holds. */
	z.object({ kind: z.literal("throw"), message: z.string(), next: z.boolean() }),
	/** Answers this and keeps it; the case calls it once the call ended. */
	z.object({ kind: z.literal("keep"), outcome: ToolOutcome }),
	/** Runs it once, then empties its write in place and answers it without one. */
	z.object({ kind: z.literal("wipe") }),
]);

/** One call's ports; each absent one passes. */
const ToolHostPorts = z.object({
	resolve: z
		.discriminatedUnion("kind", [
			/** `cancelled`: the caller's work already ended. `unmount`: that mount, by its place, leaves first. */
			z.object({
				kind: z.literal("bind"),
				cancelled: z.literal(true).exactOptional(),
				unmount: z.int().min(0).exactOptional(),
			}),
			z.object({ kind: z.literal("refuse"), error: ToolFailure }),
			z.object({ kind: z.literal("throw"), message: z.string() }),
		])
		.exactOptional(),
	admit: z
		.discriminatedUnion("kind", [
			z.object({ kind: z.literal("refuse"), error: ToolFailure }),
			z.object({ kind: z.literal("throw"), message: z.string() }),
		])
		.exactOptional(),
	around: ToolHostAround.exactOptional(),
	settled: z
		.discriminatedUnion("kind", [
			z.object({ kind: z.literal("note"), note: z.string() }),
			z.object({ kind: z.literal("answer"), outcome: ToolOutcome }),
			z.object({ kind: z.literal("throw"), message: z.string() }),
			/** Empties the write in place and answers without one. */
			z.object({ kind: z.literal("wipe") }),
		])
		.exactOptional(),
});

const ToolHostCall = z.object({
	tool: z.string(),
	input: z.unknown(),
	restores: z.literal(true).exactOptional(),
	room: z.int().min(0).exactOptional(),
	/** The listing as the caller was shown it; its fingerprint goes with the call. */
	shown: ToolListing.exactOptional(),
	ports: ToolHostPorts.exactOptional(),
});

/** What a handler was given. */
const ToolHostRun = z.object({ input: z.unknown(), room: z.int().min(0).exactOptional(), restores: z.boolean() });

const ToolHostAnswer = z.object({
	outcome: ToolOutcome,
	rendered: z.object({
		text: z.string(),
		isError: z.boolean(),
		structured: z.record(z.string(), z.unknown()).exactOptional(),
	}),
	/** Ports and handler runs, in order. */
	ports: z.array(z.enum(["resolve", "admit", "around", "run", "settled", "release"])),
	runs: z.array(ToolHostRun),
	/** The kept `next`, called after the call ended. */
	late: ToolOutcome.exactOptional(),
});
type ToolHostAnswer = z.infer<typeof ToolHostAnswer>;

////////////////////////////////
//  Functions & Helpers

function scriptedOf(answer: ToolHostScripted): ScriptedRan {
	if (answer.kind === "throw") return { throws: answer.message };
	const carried = {
		...(answer.effect === undefined ? {} : { effect: answer.effect }),
		...(answer.slots === undefined ? {} : { slots: answer.slots }),
	};
	if (answer.kind === "failure") return { ok: false, error: answer.error, ...carried };
	return {
		ok: true,
		value: answer.value as Json,
		...carried,
		...(answer.note === undefined ? {} : { note: answer.note }),
	};
}

const isObject = (value: unknown): value is Record<string, unknown> =>
	typeof value === "object" && value !== null && !Array.isArray(value);

/** Empties the outcome's write where it lies, and drops it. */
function wiped(outcome: ToolOutcome): ToolOutcome {
	const { effect, ...rest } = outcome;
	if (effect?.kind === "written") effect.files.length = 0;
	return rest;
}

const bound = async (envelope: Envelope<string>): Promise<Resolved<string>> => ({
	ok: true,
	bound: { context: envelope.caller },
});

function mountedOn(host: ToolHost<string, string>, source: string, tools: readonly Tool<string>[]): void {
	if (!host.mount({ source, tools }).ok) throw new Error("the pack did not mount");
}

/** One pack run: its answers and the planted tree. Calls run one at a time. */
export async function mountedPack(run: {
	folder: string;
	tree: TreeEntry[];
	source: string;
	/** Made once the tree is planted. */
	tools(): Promise<Tool<string>[]>;
	settled(outcome: ToolOutcome): void;
	maxInputBytes?: number;
	calls: readonly PackCall[];
}): Promise<{ answers: ToolOutcome[]; tree: TreeEntry[] }> {
	plant(run.folder, run.tree);
	const host = new ToolHost<string, string>({
		resolve: bound,
		...(run.maxInputBytes === undefined ? {} : { maxInputBytes: run.maxInputBytes }),
		settled: async (_call, outcome) => {
			run.settled(outcome);
			return outcome;
		},
	});
	mountedOn(host, run.source, await run.tools());
	const answers: ToolOutcome[] = [];
	for (const [index, call] of run.calls.entries()) {
		if (call.plant !== undefined) plant(run.folder, call.plant);
		const room = call.room === undefined ? {} : { room: call.room };
		const envelope = {
			caller: call.caller ?? "case",
			id: `call-${index}`,
			tool: call.tool,
			input: call.input,
			...room,
		};
		const controller = new AbortController();
		const timer =
			call.cancelAfterMs === undefined ? undefined : setTimeout(() => controller.abort(), call.cancelAfterMs);
		try {
			answers.push(await host.call(envelope, controller.signal));
		} finally {
			if (timer !== undefined) clearTimeout(timer);
		}
	}
	return { answers, tree: dumped(run.folder) };
}

/** A pack's descriptors, as a host lists them. */
export function packDescriptors(source: string, tools: readonly Tool<string>[]): ToolDescriptor[] {
	const host = new ToolHost<string, string>({ resolve: bound });
	mountedOn(host, source, tools);
	return host.descriptors();
}

////////////////////////////////
//  Group

export const toolHost = caseGroup("toolHost", {
	shapes: {
		ToolHostScripted,
		ToolHostTool,
		ToolHostMount,
		ToolHostAround,
		ToolHostPorts,
		ToolHostCall,
		ToolHostRun,
		ToolHostAnswer,
	},
	kinds: {
		/** Mounts in order, then each call after the one before settled. */
		run: kind(
			z.object({
				maxInputBytes: z.int().min(0).exactOptional(),
				mounts: z.array(ToolHostMount),
				calls: z.array(ToolHostCall),
			}),
			z.object({
				/** Each mount's problems; none when it mounted. */
				mounts: z.array(
					z.array(
						z.object({ tool: z.string(), code: z.string(), issues: z.array(z.string()).exactOptional() }),
					),
				),
				descriptors: z.array(ToolDescriptor),
				listings: z.array(ToolListing),
				calls: z.array(ToolHostAnswer),
			}),
			async (input) => {
				let answer: ToolHostAnswer | undefined;
				let script: z.infer<typeof ToolHostCall> | undefined;
				let kept: Next<undefined> | undefined;
				/** Read through a call, which the flow does not narrow. */
				const keptNow = (): Next<undefined> | undefined => kept;
				const log = (port: ToolHostAnswer["ports"][number]) => answer?.ports.push(port);
				/** Each mount's handle, by its place; none where it was refused. */
				const unmounts: ((() => void) | undefined)[] = [];
				const ports: HostPorts<string, undefined> = {
					resolve: async () => {
						log("resolve");
						const held = script?.ports?.resolve ?? { kind: "bind" };
						if (held.kind === "throw") throw new Error(held.message);
						if (held.kind === "refuse") return { ok: false, error: held.error };
						if (held.unmount !== undefined) unmounts[held.unmount]?.();
						const caller = new AbortController();
						if (held.cancelled === true) caller.abort();
						return {
							ok: true,
							bound: { context: undefined, signal: caller.signal, release: () => log("release") },
						};
					},
					admit: async () => {
						log("admit");
						const held = script?.ports?.admit;
						if (held?.kind === "throw") throw new Error(held.message);
						return held?.error;
					},
					around: async (_call, next) => {
						log("around");
						const held = script?.ports?.around;
						if (held === undefined) return next();
						switch (held.kind) {
							case "next": {
								const { input: rewrite, times } = held;
								const started = Array.from({ length: times }, () =>
									rewrite === undefined ? next() : next(rewrite as Json),
								);
								const last = (await Promise.all(started)).at(-1);
								if (last === undefined) throw new Error("No next ran.");
								return last;
							}
							case "replace":
								await next();
								return held.outcome;
							case "throw":
								if (held.next) void next();
								throw new Error(held.message);
							case "keep":
								kept = next;
								return held.outcome;
							case "wipe":
								return wiped(await next());
						}
					},
					settled: async (_call, outcome) => {
						log("settled");
						const held = script?.ports?.settled;
						if (held?.kind === "throw") throw new Error(held.message);
						if (held?.kind === "answer") return held.outcome;
						if (held?.kind === "note") return { ...outcome, note: held.note };
						if (held?.kind === "wipe") return wiped(outcome);
						return outcome;
					},
				};
				const host = new ToolHost<string, undefined>({
					...ports,
					...(input.maxInputBytes === undefined ? {} : { maxInputBytes: input.maxInputBytes }),
				});

				const mounts = input.mounts.map((mount) => {
					const tools = mount.tools.map((held): Tool<undefined> => {
						const made = scriptedTool<undefined>(
							{
								...held.listing,
								outputSchema: held.outputSchema,
								...(held.readOnly === undefined ? {} : { readOnly: held.readOnly }),
							},
							held.answers.map(scriptedOf),
							(given, call) => {
								log("run");
								answer?.runs.push({
									input: given,
									...(call.room === undefined ? {} : { room: call.room }),
									restores: call.restores,
								});
							},
						);
						const rules = (held.rules ?? []).map(({ message, key }) => ({
							message,
							holds: (given: Json) => !(isObject(given) && key in given),
						}));
						return { ...made, rules };
					});
					const made = host.mount({
						source: mount.source,
						tools,
						answered: mount.answered,
						...(mount.readOnly === undefined ? {} : { readOnly: mount.readOnly }),
					});
					unmounts.push(made.ok ? made.unmount : undefined);
					return made.ok ? [] : made.problems;
				});

				const calls: ToolHostAnswer[] = [];
				for (const [index, call] of input.calls.entries()) {
					script = call;
					kept = undefined;
					answer = {
						outcome: { status: "unknown" },
						rendered: { text: "", isError: true },
						ports: [],
						runs: [],
					};
					const outcome = await host.call(
						{
							caller: "case",
							id: `c${index + 1}`,
							tool: call.tool,
							input: call.input,
							...(call.restores === undefined ? {} : { restores: call.restores }),
							...(call.room === undefined ? {} : { room: call.room }),
							...(call.shown === undefined ? {} : { expects: shapeOf(call.shown) }),
						},
						new AbortController().signal,
					);
					const next = keptNow();
					const late = next === undefined ? undefined : await next();
					calls.push({
						...answer,
						outcome,
						rendered: rendered(outcome),
						...(late === undefined ? {} : { late }),
					});
				}
				return { mounts, descriptors: host.descriptors(), listings: host.listings(), calls };
			},
		),
	},
	sources: casesFor("toolHost", toolHostCases),
});
