// Each tool pack's listing schemas as Rust constants.

import { FILES_DESCRIPTORS } from "@nyaaai/agentic/files/pack";
import { SHELL_DESCRIPTORS } from "@nyaaai/agentic/shell/pack";
import { SKILL_DESCRIPTORS } from "@nyaaai/agentic/skills/pack";
import type { Declared } from "@nyaaai/agentic/tools/tool";
import { stringifyJson } from "@nyaaai/contract/json";
import { snake } from "@nyaaai/testkit/rustNames";
import { rustModule, rustText } from "./rustConstants";

////////////////////////////////
//  Interfaces & Types

interface Pack {
	name: string;
	descriptors: Readonly<Record<string, Declared>>;
	/** Generated Rust module. */
	file: string;
}

////////////////////////////////
//  Constants

/** One entry a pack. */
const PACKS: readonly Pack[] = [
	{ name: "files", descriptors: FILES_DESCRIPTORS, file: "rust/agentic/src/files/listings.rs" },
	{ name: "shell", descriptors: SHELL_DESCRIPTORS, file: "rust/agentic/src/shell/listings.rs" },
	{ name: "skills", descriptors: SKILL_DESCRIPTORS, file: "rust/agentic/src/skills/listings.rs" },
];

////////////////////////////////
//  Functions & Helpers

/** `pub mod <tool> { INPUT, OUTPUT }`. */
function toolModule(descriptor: Declared): string {
	const input = rustText("INPUT", stringifyJson(descriptor.inputSchema));
	const output = rustText("OUTPUT", stringifyJson(descriptor.outputSchema));
	return `pub mod ${snake(descriptor.name)} {\n${input}${output}}\n`;
}

/** Each pack's module, as its descriptors list them. */
export function packListingsRust(): Map<string, string> {
	return new Map(
		PACKS.map((pack) => [
			pack.file,
			rustModule(`Listing schemas of the ${pack.name} pack, from scripts/packListings.ts.`, [
				...Object.values(pack.descriptors).map(toolModule),
			]),
		]),
	);
}
