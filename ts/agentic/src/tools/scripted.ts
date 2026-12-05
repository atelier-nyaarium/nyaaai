// A tool that answers from a script, for tests.

import type { Json } from "@nyaaai/contract/schemaExport";
import { noScriptedAnswer } from "../prompts";
import type { Declared, Invocation, Ran, Tool } from "./tool";

////////////////////////////////
//  Interfaces & Types

/** One call's answer; `throws` is a crash with that message. */
export type Scripted = Ran | { throws: string };

////////////////////////////////
//  Functions & Helpers

/** Takes its answers off the front of `script`, then crashes. `seen` is told each call before it answers. */
export function scriptedTool<C>(
	descriptor: Declared,
	script: Scripted[],
	seen?: (input: Json, call: Invocation<C>) => void,
): Tool<C> {
	return {
		descriptor,
		run: async (input, call) => {
			seen?.(input, call);
			const next = script.shift();
			if (next === undefined) throw new Error(noScriptedAnswer({ name: descriptor.name }));
			if ("throws" in next) throw new Error(next.throws);
			return next;
		},
	};
}
