// A tool's declaration, from contract shapes.

import type { Json } from "@nyaaai/contract/schemaExport";
import type { AnyShape } from "@nyaaai/contract/shape";
import { strictSchemaOf } from "@nyaaai/contract/strictSchema";
import type { Declared } from "./tool";

////////////////////////////////
//  Interfaces & Types

export interface Traits {
	readOnly?: true;
	concurrent?: true;
	restores?: true;
}

////////////////////////////////
//  Constants

export const READER = { readOnly: true, concurrent: true } as const;

////////////////////////////////
//  Functions & Helpers

/** Adds each named property's description. */
export function described(schema: Json, texts: Readonly<Record<string, string>>): Json {
	if (typeof schema !== "object" || schema === null || Array.isArray(schema)) return schema;
	const properties = schema["properties"];
	if (typeof properties !== "object" || properties === null || Array.isArray(properties)) return schema;
	const held: Record<string, Json> = {};
	for (const [name, property] of Object.entries(properties)) {
		const text = texts[name];
		const isObject = typeof property === "object" && property !== null && !Array.isArray(property);
		held[name] = text !== undefined && isObject ? { ...property, description: text } : property;
	}
	return { ...schema, properties: held };
}

export function declared(
	name: string,
	description: string,
	input: AnyShape,
	output: AnyShape,
	texts: Readonly<Record<string, string>> = {},
	traits: Traits,
): Declared {
	return {
		name,
		description,
		inputSchema: described(strictSchemaOf(input), texts) as Record<string, Json>,
		...(traits.concurrent === undefined ? {} : { concurrent: true }),
		...(traits.restores === undefined ? {} : { restores: true }),
		outputSchema: strictSchemaOf(output, "output") as Record<string, Json>,
		...(traits.readOnly === undefined ? {} : { readOnly: true }),
	};
}
