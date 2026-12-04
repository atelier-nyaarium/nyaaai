// A run's tools: what the model is shown, and the check of a call's input before the host runs it.

import { parseJson } from "@nyaaai/contract/json";
import { numberText } from "@nyaaai/contract/number";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { ToolAnswer, ToolListing } from "@nyaaai/contract/shapes/conversation";
import type { ToolSpec } from "@nyaaai/contract/shapes/step";
import { type Issue, normalizeSchema, validate } from "@nyaaai/contract/strictSchema";
import {
	invalidInputFix,
	malformedInput,
	malformedInputFix,
	refusalText,
	unknownTool,
	unknownToolFix,
} from "../prompts";
import { cleanSchema, nullableOptionals, type Schema, withoutNulls } from "../schemaProjection";

////////////////////////////////
//  Interfaces & Types

export type CheckedInput = { ok: true; input: unknown } | { ok: false; answer: ToolAnswer };

/** A listing with the schema its calls are checked against. */
export interface Tool {
	listing: ToolListing;
	schema: Json;
}

////////////////////////////////
//  Functions & Helpers

export function toolSpecs(listings: readonly ToolListing[]): ToolSpec[] {
	return listings.map((tool) => ({
		name: tool.name,
		description: tool.description,
		parameters: nullableOptionals(cleanSchema(tool.inputSchema)),
	}));
}

export function toolsOf(listings: readonly ToolListing[]): Map<string, Tool> {
	return new Map(
		listings.map((listing) => [listing.name, { listing, schema: normalizeSchema(listing.inputSchema as Json) }]),
	);
}

/** One line an issue, its path first. */
export function issueLines(issues: readonly Issue[]): string[] {
	return issues.map((issue) => {
		const path = issue.path.map((part) => (typeof part === "number" ? numberText(part) : part)).join(".");
		return path === "" ? `${issue.message}.` : `${path}: ${issue.message}.`;
	});
}

function refusal(code: string, message: string, fix: string): CheckedInput {
	return {
		ok: false,
		answer: {
			status: "refused",
			error: { code, message, fix },
			result: { text: refusalText({ message, fix }), isError: true },
		},
	};
}

/** A call's input, parsed and held to its listing's schema; else the refusal the model is told. */
export function checkedInput(tool: Tool | undefined, name: string, argumentsText: string): CheckedInput {
	if (tool === undefined) return refusal("unknownTool", unknownTool({ name }), unknownToolFix);
	const parsed = parseJson(argumentsText);
	if (parsed === undefined) return refusal("malformedInput", malformedInput({ name }), malformedInputFix);
	const input = withoutNulls(tool.schema as Schema, parsed);
	const issues = validate(tool.schema, input as Json);
	if (issues.length === 0) return { ok: true, input };
	return refusal("invalidInput", issueLines(issues).join("\n"), invalidInputFix({ name }));
}
