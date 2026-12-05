// The tool host: what is mounted, and the one path every call takes.

import { jsString } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { ToolAnswer, ToolCall, ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { CallEffect } from "@nyaaai/contract/shapes/thread";
import type { ToolDescriptor, ToolOutcome } from "@nyaaai/contract/shapes/tool";
import { normalizeSchema, schemaProblems, validate } from "@nyaaai/contract/strictSchema";
import { utf8Length } from "@nyaaai/contract/text";
import { answersItself, shapeOf } from "../conversation/tools";
import { told } from "../kinds/join";
import {
	cancelled,
	cancelledFix,
	crashed,
	crashedFix,
	hostFailed,
	hostFailedFix,
	inputTooLarge,
	inputTooLargeFix,
	invalidInputFix,
	invalidOutput,
	invalidOutputFix,
	nextAfterEnd,
	toolChanged,
	toolRemoved,
	toolStaleFix,
	toolStaleNoReloadFix,
	unknownTool,
	unknownToolFix,
} from "../prompts";
import { answerOf, failed, issueLines } from "./render";
import type {
	Bound,
	Envelope,
	HostOptions,
	Mount,
	MountCode,
	Mounted,
	MountProblem,
	Next,
	Ran,
	Settled,
	Tool,
} from "./tool";

////////////////////////////////
//  Interfaces & Types

interface Held<C> {
	tool: Tool<C>;
	descriptor: ToolDescriptor;
	/** Normalized. */
	input: Json;
	output: Json;
	/** As a conversation fingerprints its listing. */
	shape: string;
}

interface Mounting<C> {
	source: string;
	tools: Held<C>[];
	answered: readonly ToolListing[];
}

type Checked = { ok: true; input: Json } | { ok: false; outcome: ToolOutcome };

////////////////////////////////
//  Constants

export const DEFAULT_MAX_INPUT_BYTES = 1024 * 1024;

const MAX_NAME_LENGTH = 64;

/** A number or a boolean in the size count. */
const SCALAR_BYTES = 8;

////////////////////////////////
//  Functions & Helpers

/** What every provider takes as a tool's name. */
function nameFits(name: string): boolean {
	if (name.length === 0 || name.length > MAX_NAME_LENGTH) return false;
	for (let at = 0; at < name.length; at++) {
		const unit = name.charCodeAt(at);
		const digit = unit >= 0x30 && unit <= 0x39;
		const letter = (unit >= 0x41 && unit <= 0x5a) || (unit >= 0x61 && unit <= 0x7a);
		if (!digit && !letter && unit !== 0x5f && unit !== 0x2d) return false;
	}
	return true;
}

/** UTF-8 bytes of every string and key; counting stops once past `limit`. */
function sizeOf(value: unknown, limit: number): number {
	let total = 0;
	const pending: unknown[] = [value];
	while (pending.length > 0 && total <= limit) {
		const next = pending.pop();
		if (typeof next === "string") total += utf8Length(next);
		// One at a time: spreading a huge array overflows the stack.
		else if (Array.isArray(next)) for (const each of next) pending.push(each);
		else if (next !== null && typeof next === "object") {
			for (const [key, each] of Object.entries(next)) {
				total += utf8Length(key);
				pending.push(each);
			}
		} else total += SCALAR_BYTES;
	}
	return total;
}

/** A descriptor less what only its host reads. */
export function listingOf(descriptor: ToolDescriptor): ToolListing {
	const { source: _source, outputSchema: _output, readOnly: _readOnly, slots: _slots, ...listing } = descriptor;
	return listing;
}

function messageOf(error: unknown): string {
	return error instanceof Error ? error.message : jsString(error);
}

function refused(code: string, message: string, fix: string): ToolOutcome {
	return failed("refused", { code, message, fix });
}

const restoring = (descriptor: ToolDescriptor): boolean =>
	descriptor.readOnly === true && (descriptor.restores === true || descriptor.pinned === true);

/** The writes that landed, as one effect: those sharing the first one's scope. A file's view is the last landed. */
function writesOf(landed: readonly CallEffect[]): CallEffect | undefined {
	const [first] = landed;
	if (first?.kind !== "written") return undefined;
	const files = new Set<string>();
	const views = new Map<string, NonNullable<typeof first.views>[number]>();
	for (const effect of landed) {
		if (effect.kind !== "written" || effect.scope !== first.scope) continue;
		for (const file of effect.files) files.add(file);
		for (const view of effect.views ?? []) views.set(view.file, view);
	}
	return {
		kind: "written",
		files: [...files],
		...(views.size === 0 ? {} : { views: [...views.values()] }),
		...(first.scope === undefined ? {} : { scope: first.scope }),
	};
}

////////////////////////////////
//  Classes

/** `K` names a caller to its door; `C` is what the consumer hands each handler. */
export class ToolHost<K, C> {
	private mounts: Mounting<C>[] = [];
	private readonly tools = new Map<string, Held<C>>();
	private readonly names = new Set<string>();
	private readonly maxInputBytes: number;

	constructor(private readonly options: HostOptions<K, C>) {
		this.maxInputBytes = options.maxInputBytes ?? DEFAULT_MAX_INPUT_BYTES;
	}

	/** All of a mount, or none of it. */
	mount(mount: Mount<C>): Mounted {
		const problems: MountProblem[] = [];
		const taken = new Set(this.names);
		const refuse = (tool: string, code: MountCode, issues?: string[]) =>
			problems.push({ tool, code, ...(issues === undefined ? {} : { issues }) });
		const named = (name: string) => {
			if (!nameFits(name)) refuse(name, "badName");
			if (taken.has(name)) refuse(name, "duplicate");
			taken.add(name);
		};
		const tools: Held<C>[] = [];
		for (const tool of mount.tools ?? []) {
			const descriptor: ToolDescriptor = { ...tool.descriptor, source: mount.source };
			const { name } = descriptor;
			named(name);
			if (answersItself(descriptor)) refuse(name, "engineAnswers");
			if (mount.readOnly === true && descriptor.readOnly !== true) refuse(name, "notReadOnly");
			if ((descriptor.restores === true || descriptor.pinned === true) && descriptor.readOnly !== true)
				refuse(name, "restoresWrite");
			const input = normalizeSchema(descriptor.inputSchema as Json);
			const inputIssues = schemaProblems(input);
			if (inputIssues.length > 0) refuse(name, "badInputSchema", issueLines(inputIssues));
			const output = normalizeSchema(descriptor.outputSchema as Json);
			const outputIssues = schemaProblems(output);
			if (outputIssues.length > 0) refuse(name, "badOutputSchema", issueLines(outputIssues));
			tools.push({ tool, descriptor, input, output, shape: shapeOf(listingOf(descriptor)) });
		}
		for (const listing of mount.answered ?? []) {
			named(listing.name);
			const traits = [listing.parks, listing.searches, listing.reloads].filter((trait) => trait === true).length;
			if (traits === 0) refuse(listing.name, "noHandler");
			if (traits > 1) refuse(listing.name, "manyTraits");
			const issues = schemaProblems(normalizeSchema(listing.inputSchema as Json));
			if (issues.length > 0) refuse(listing.name, "badInputSchema", issueLines(issues));
		}
		if (problems.length > 0) return { ok: false, problems };

		const mounting: Mounting<C> = { source: mount.source, tools, answered: [...(mount.answered ?? [])] };
		this.mounts.push(mounting);
		for (const held of tools) this.tools.set(held.descriptor.name, held);
		for (const name of taken) this.names.add(name);
		told(this.options.onChange);
		return {
			ok: true,
			unmount: () => {
				if (!this.mounts.includes(mounting)) return;
				this.mounts = this.mounts.filter((each) => each !== mounting);
				for (const held of mounting.tools) {
					this.tools.delete(held.descriptor.name);
					this.names.delete(held.descriptor.name);
				}
				for (const listing of mounting.answered) this.names.delete(listing.name);
				told(this.options.onChange);
			},
		};
	}

	/** Every mounted tool with a handler, in mount order. */
	descriptors(): ToolDescriptor[] {
		return this.mounts.flatMap((mount) => mount.tools.map((held) => held.descriptor));
	}

	/** What a conversation's options take, in mount order. */
	listings(): ToolListing[] {
		return this.mounts.flatMap((mount) => [
			...mount.tools.map((held) => listingOf(held.descriptor)),
			...mount.answered,
		]);
	}

	/** The engine's door. */
	async answer(caller: K, call: ToolCall, signal: AbortSignal): Promise<ToolAnswer> {
		const { id, tool, input, restores, room, shape } = call;
		return answerOf(
			await this.call(
				{
					caller,
					id,
					tool,
					input,
					...(restores === undefined ? {} : { restores }),
					...(room === undefined ? {} : { room }),
					...(shape === undefined ? {} : { expects: shape }),
				},
				signal,
			),
		);
	}

	/** Every door's path. Never rejects. */
	async call(envelope: Envelope<K>, signal: AbortSignal): Promise<ToolOutcome> {
		const settled: Settled<K, C> = { envelope };
		let bound: Bound<C> | undefined;
		let outcome: ToolOutcome;
		try {
			const resolved = await this.options.resolve(envelope);
			if (resolved.ok) {
				bound = resolved.bound;
				settled.context = bound.context;
				const held = this.tools.get(envelope.tool);
				if (held !== undefined) settled.descriptor = held.descriptor;
				const name = envelope.tool;
				// A caller that was shown the tool is told it left, not that it never was.
				if (held === undefined && envelope.expects !== undefined)
					outcome = this.stale("toolRemoved", toolRemoved({ name }));
				else if (held === undefined) outcome = refused("unknownTool", unknownTool({ name }), unknownToolFix);
				else if (envelope.expects !== undefined && envelope.expects !== held.shape)
					outcome = this.stale("toolChanged", toolChanged({ name }));
				// Traits are outside the shape: a restore runs only on a tool that restores now.
				else if (envelope.restores === true && !restoring(held.descriptor))
					outcome = this.stale("toolChanged", toolChanged({ name }));
				else outcome = await this.admitted(envelope, held, bound, signal);
			} else outcome = failed("refused", resolved.error);
		} catch (error) {
			outcome = this.hostFailed(envelope.tool, error);
		}
		// A copy: `settled` may change the outcome in place.
		const receipt = outcome.effect === undefined ? undefined : structuredClone(outcome.effect);
		try {
			outcome = (await this.options.settled?.(settled, outcome)) ?? outcome;
		} catch (error) {
			outcome = this.hostFailed(envelope.tool, error);
		}
		outcome = this.kept(outcome, receipt);
		try {
			bound?.release?.();
		} catch {
			// The call's outcome stands.
		}
		return outcome;
	}

	/** The tool was replaced or unmounted between a caller's check and its call. */
	private stale(code: "toolChanged" | "toolRemoved", message: string): ToolOutcome {
		const reload = this.mounts.flatMap((mount) => mount.answered).find((listing) => listing.reloads === true)?.name;
		return refused(code, message, reload === undefined ? toolStaleNoReloadFix : toolStaleFix({ reload }));
	}

	private hostFailed(name: string, error: unknown): ToolOutcome {
		return failed("failed", {
			code: "hostFailed",
			message: hostFailed({ name, message: messageOf(error) }),
			fix: hostFailedFix,
		});
	}

	/** A landed write outlives what came after it; writes of its scope join it. */
	private kept(outcome: ToolOutcome, effect: CallEffect | undefined): ToolOutcome {
		if (effect?.kind !== "written") return outcome;
		// The receipt leads for scope and ends for views: the last landed view wins.
		const joined = writesOf(outcome.effect === undefined ? [effect] : [effect, outcome.effect, effect]);
		return joined === undefined ? outcome : { ...outcome, effect: joined };
	}

	private async admitted(
		envelope: Envelope<K>,
		held: Held<C>,
		bound: Bound<C>,
		door: AbortSignal,
	): Promise<ToolOutcome> {
		const { descriptor } = held;
		const { context } = bound;
		const denied = await this.options.admit?.({ envelope, descriptor, context });
		if (denied !== undefined) return failed("refused", denied);
		const checked = this.checked(held, envelope.input);
		if (!checked.ok) return checked.outcome;

		const signal = bound.signal === undefined ? door : AbortSignal.any([door, bound.signal]);
		const landed: CallEffect[] = [];
		const started: Promise<ToolOutcome>[] = [];
		let open = true;
		const run = async (input: Json, nextContext: C): Promise<ToolOutcome> => {
			try {
				// A wrapper may have changed the input in place.
				const again = this.checked(held, input);
				const outcome = again.ok
					? await this.ran(held, again.input, nextContext, envelope, signal)
					: again.outcome;
				// A copy: the wrapper may change the outcome in place.
				if (outcome.effect?.kind === "written") landed.push(structuredClone(outcome.effect));
				return outcome;
			} catch (error) {
				return this.hostFailed(descriptor.name, error);
			}
		};
		const next: Next<C> = (input = checked.input, nextContext = context) => {
			if (!open) return Promise.resolve(this.hostFailed(descriptor.name, new Error(nextAfterEnd)));
			const running = run(input, nextContext);
			started.push(running);
			return running;
		};
		let outcome: ToolOutcome;
		try {
			outcome =
				this.options.around === undefined
					? await next()
					: await this.options.around({ envelope, descriptor, context, input: checked.input, signal }, next);
		} catch (error) {
			outcome = this.hostFailed(descriptor.name, error);
		}
		open = false;
		// A wrapper may answer or throw while a handler it started still runs.
		await Promise.all(started);
		return this.kept(outcome, writesOf(landed));
	}

	/** The size limit, the schema, then the tool's own rules. */
	private checked(held: Held<C>, input: unknown): Checked {
		const { name } = held.descriptor;
		if (sizeOf(input, this.maxInputBytes) > this.maxInputBytes)
			return {
				ok: false,
				outcome: refused(
					"inputTooLarge",
					inputTooLarge({ name, limit: numberText(this.maxInputBytes) }),
					inputTooLargeFix,
				),
			};
		const invalid = (lines: string[]): Checked => ({
			ok: false,
			outcome: refused("invalidInput", lines.join("\n"), invalidInputFix({ name })),
		});
		const issues = validate(held.input, input as Json);
		if (issues.length > 0) return invalid(issueLines(issues));
		const broken = (held.tool.rules ?? []).filter((rule) => !rule.holds(input as Json));
		if (broken.length > 0) return invalid(broken.map((rule) => rule.message));
		return { ok: true, input: input as Json };
	}

	private async ran(
		held: Held<C>,
		input: Json,
		context: C,
		envelope: Envelope<K>,
		signal: AbortSignal,
	): Promise<ToolOutcome> {
		const { name } = held.descriptor;
		const stopped = (): ToolOutcome =>
			failed("cancelled", { code: "cancelled", message: cancelled({ name }), fix: cancelledFix });
		if (signal.aborted) return stopped();
		let ran: Ran;
		try {
			ran = await held.tool.run(input, {
				id: envelope.id,
				signal,
				context,
				...(envelope.room === undefined ? {} : { room: envelope.room }),
				restores: envelope.restores === true,
			});
		} catch (error) {
			if (signal.aborted) return stopped();
			return failed("failed", {
				code: "crashed",
				message: crashed({ name, message: messageOf(error) }),
				fix: crashedFix,
			});
		}
		const carried = {
			...(ran.effect === undefined ? {} : { effect: ran.effect }),
			...(ran.slots === undefined ? {} : { slots: ran.slots }),
		};
		if (!ran.ok) return { status: "refused", error: ran.error, ...carried };
		const noted = ran.note === undefined ? {} : { note: ran.note };
		const issues = validate(held.output, ran.value);
		if (issues.length === 0) return { status: "ok", value: ran.value, ...carried, ...noted };
		// A landed write cannot be refused.
		if (ran.effect?.kind === "written")
			return { status: "ok", value: ran.value, ...carried, ...noted, issues: issueLines(issues) };
		// The model reads none of it, so what it claims to have shown is dropped.
		return failed("failed", { code: "invalidOutput", message: invalidOutput({ name }), fix: invalidOutputFix });
	}
}
