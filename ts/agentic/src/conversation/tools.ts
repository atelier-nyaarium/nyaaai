// A run's tools: what the model is shown, and what the engine reads of a call before its host runs it.

import { fingerprint } from "@nyaaai/contract/fingerprint";
import { canonicalJson, parseJson } from "@nyaaai/contract/json";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { ToolAnswer, ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { ToolSpec } from "@nyaaai/contract/shapes/step";
import { normalizeSchema, validate } from "@nyaaai/contract/strictSchema";
import { invalidInputFix, malformedInput, malformedInputFix, unknownTool, unknownToolFix } from "../prompts";
import { cleanSchema, nullableOptionals, type Schema, withoutNulls } from "../schemaProjection";
import { answerOf, failed, issueLines } from "../tools/render";

////////////////////////////////
//  Interfaces & Types

export type CheckedInput = { ok: true; input: unknown } | { ok: false; answer: ToolAnswer };

/** A listing with the schema its calls are read against. */
export interface Tool {
	listing: ToolListing;
	schema: Json;
	/** Fingerprint of what the model is shown of it. */
	shape: string;
}

////////////////////////////////
//  Functions & Helpers

function specOf(tool: ToolListing): ToolSpec {
	return {
		name: tool.name,
		description: tool.description,
		parameters: nullableOptionals(cleanSchema(tool.inputSchema)),
	};
}

export function toolSpecs(listings: readonly ToolListing[]): ToolSpec[] {
	return listings.map(specOf);
}

/** Fingerprint of what a model is shown of a tool: its name, description and parameters. */
export const shapeOf = (listing: ToolListing): string => fingerprint([canonicalJson(specOf(listing))]);

export function toolsOf(listings: readonly ToolListing[]): Map<string, Tool> {
	return new Map(
		listings.map((listing) => [
			listing.name,
			{ listing, schema: normalizeSchema(listing.inputSchema as Json), shape: shapeOf(listing) },
		]),
	);
}

/** The engine answers its calls; no host runs them. */
export const answersItself = (listing: ToolListing): boolean =>
	listing.parks === true || listing.searches === true || listing.reloads === true;

export function refusal(code: string, message: string, fix: string): ToolAnswer {
	return answerOf(failed("refused", { code, message, fix }));
}

/** The answer to a call that names no listed tool. */
export const unknownAnswer = (name: string): ToolAnswer =>
	refusal("unknownTool", unknownTool({ name }), unknownToolFix);

/** A call's input, parsed for the nullable projection. Its host checks it against the schema. */
export function parsedInput(tool: Tool, argumentsText: string): CheckedInput {
	const { name } = tool.listing;
	const parsed = parseJson(argumentsText);
	if (parsed === undefined)
		return { ok: false, answer: refusal("malformedInput", malformedInput({ name }), malformedInputFix) };
	return { ok: true, input: withoutNulls(tool.schema as Schema, parsed) };
}

/** As `parsedInput`, then held to the schema: for a call the engine answers, and for a read it may run again. */
export function checkedInput(tool: Tool, argumentsText: string): CheckedInput {
	const { name } = tool.listing;
	const parsed = parsedInput(tool, argumentsText);
	if (!parsed.ok) return parsed;
	const issues = validate(tool.schema, parsed.input as Json);
	if (issues.length === 0) return parsed;
	return { ok: false, answer: refusal("invalidInput", issueLines(issues).join("\n"), invalidInputFix({ name })) };
}
