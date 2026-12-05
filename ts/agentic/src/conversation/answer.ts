// A run's final answer, held to its schema.

import { parseJson } from "@nyaaai/contract/json";
import type { Json } from "@nyaaai/contract/schemaExport";
import type { AnswerSpec } from "@nyaaai/contract/shapes/conversation";
import type { CanonicalRequest } from "@nyaaai/contract/shapes/step";
import { normalizeSchema, schemaProblems, validate } from "@nyaaai/contract/strictSchema";
import { trimText } from "@nyaaai/contract/text";
import { answerNotJson } from "../prompts";
import { type Schema, withoutNulls } from "../schemaProjection";
import { issueLines } from "../tools/render";

////////////////////////////////
//  Interfaces & Types

export type CheckedAnswer = { ok: true; answer: unknown } | { ok: false; issues: string[] };

////////////////////////////////
//  Functions & Helpers

/** The schema a request sends for an answer. */
export const answerSchema = (spec: AnswerSpec | undefined): Pick<CanonicalRequest, "schema"> =>
	spec === undefined ? {} : { schema: { name: spec.name, json: spec.schema } };

/** The text inside one fenced block around the whole answer, or the text. */
export function unfenced(text: string): string {
	const trimmed = trimText(text);
	const first = trimmed.indexOf("\n");
	if (!trimmed.startsWith("```") || !trimmed.endsWith("```") || first < 0) return trimmed;
	return trimmed.slice(first + 1, -3);
}

/** Why the schema cannot be held to: what the validator does not check. */
export function answerProblems(spec: AnswerSpec): string[] {
	return issueLines(schemaProblems(normalizeSchema(spec.schema as Json)));
}

export function checkedAnswer(spec: AnswerSpec, text: string): CheckedAnswer {
	const parsed = parseJson(unfenced(text));
	if (parsed === undefined) return { ok: false, issues: [answerNotJson] };
	const schema = normalizeSchema(spec.schema as Json);
	const answer = withoutNulls(schema as Schema, parsed);
	const issues = validate(schema, answer as Json);
	return issues.length === 0 ? { ok: true, answer } : { ok: false, issues: issueLines(issues) };
}
