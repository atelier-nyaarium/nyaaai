// The model tester's tools, on a tool host.

import { numberText } from "@nyaaai/contract/number";
import { z } from "@nyaaai/contract/shape";
import { asciiLower } from "@nyaaai/contract/text";
import { declared, READER } from "../tools/declare";
import { ToolHost } from "../tools/host";
import type { Tool } from "../tools/tool";
import type { TesterTools } from "./types";

////////////////////////////////
//  Constants

const NOTES: Readonly<Record<string, string>> = { "notes/TODO.md": "foo\nbar\nbaz" };

const RatioInput = z.object({ numerator: z.number(), denominator: z.number() });
type RatioInput = z.infer<typeof RatioInput>;

const NoteInput = z.object({ path: z.string() });
type NoteInput = z.infer<typeof NoteInput>;

export const TESTER_DESCRIPTORS = {
	calculate_ratio: declared(
		"calculate_ratio",
		"Calculate the ratio of two numbers (A/B)",
		RatioInput,
		z.object({ value: z.number(), message: z.string() }),
		{ numerator: "Number to be divided (A)", denominator: "Number to divide by (B)" },
		READER,
	),
	read_note: declared(
		"read_note",
		"Read a note's whole text by its path",
		NoteInput,
		z.object({ path: z.string(), text: z.string() }),
		{ path: "Note path, such as notes/ideas.md" },
		READER,
	),
} as const;

/** Refuses a zero denominator. */
export const DENOMINATOR_ZERO = "Denominator cannot be zero";

const RATIO_TOOL: Tool<undefined> = {
	descriptor: TESTER_DESCRIPTORS.calculate_ratio,
	rules: [{ message: DENOMINATOR_ZERO, holds: (input) => (input as RatioInput).denominator !== 0 }],
	run: async (input) => {
		const { numerator, denominator } = input as RatioInput;
		const value = numerator / denominator;
		return {
			ok: true,
			value: { value, message: `${numberText(numerator)} / ${numberText(denominator)} = ${numberText(value)}` },
		};
	},
};

const NOTE_TOOL: Tool<undefined> = {
	descriptor: TESTER_DESCRIPTORS.read_note,
	run: async (input) => {
		const { path } = input as NoteInput;
		const text = Object.hasOwn(NOTES, path) ? NOTES[path] : undefined;
		if (text !== undefined) return { ok: true, value: { path, text } };
		const names = Object.keys(NOTES);
		const named = names.find((each) => asciiLower(each) === asciiLower(path));
		return {
			ok: false,
			error: {
				code: "missing",
				message: `\`${path}\` doesn't exist.`,
				fix: named === undefined ? `Notes: ${names.join(", ")}.` : `Did you mean \`${named}\`?`,
			},
		};
	},
};

////////////////////////////////
//  Functions & Helpers

/** A fresh host per call of `tools`. */
export function testerTools(): TesterTools {
	return {
		tools: () => {
			const host = new ToolHost<undefined, undefined>({
				resolve: async () => ({ ok: true, bound: { context: undefined } }),
			});
			const mounted = host.mount({ source: "tester", tools: [RATIO_TOOL, NOTE_TOOL] });
			if (!mounted.ok) throw new Error("The tester's tools do not mount.");
			return {
				listings: () => host.listings(),
				call: (call, signal) => host.answer(undefined, call, signal),
			};
		},
		noteTool: TESTER_DESCRIPTORS.read_note.name,
		ratioTool: TESTER_DESCRIPTORS.calculate_ratio.name,
	};
}
