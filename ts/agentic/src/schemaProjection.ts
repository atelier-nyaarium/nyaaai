// Provider JSON schema projections.

import type { Json } from "@nyaaai/contract/schemaExport";
import { MAX_VALIDATE_DEPTH, validate } from "@nyaaai/contract/strictSchema";

////////////////////////////////
//  Interfaces & Types

/** @unknown JSON Schema nodes. */
export interface Schema {
	[key: string]: unknown;
	$schema?: unknown;
	additionalProperties?: unknown;
	anyOf?: unknown;
	const?: unknown;
	description?: unknown;
	enum?: unknown;
	format?: unknown;
	items?: unknown;
	oneOf?: unknown;
	properties?: unknown;
	required?: unknown;
	type?: unknown;
}

////////////////////////////////
//  Functions & Helpers

function isSchema(value: unknown): value is Schema {
	return typeof value === "object" && value !== null && !Array.isArray(value);
}

function removeFormat(node: unknown): void {
	if (Array.isArray(node)) {
		node.forEach(removeFormat);
		return;
	}
	if (!isSchema(node)) return;
	if (node.format === "uri" || node.format === "uri-reference") {
		delete node.format;
	}
	for (const key in node) {
		removeFormat(node[key]);
	}
}

/** Removes unsupported formats and closes the root object. */
export function cleanSchema(schema: Schema): Schema {
	const jsonSchema = structuredClone(schema);
	if (jsonSchema.$schema) delete jsonSchema.$schema;
	if (jsonSchema.type === "object") {
		jsonSchema.additionalProperties = false;
		removeFormat(jsonSchema);
	}
	return jsonSchema;
}

function requiredOf(schema: Schema): Set<unknown> {
	return new Set(Array.isArray(schema.required) ? schema.required : []);
}

function branchesOf(schema: Schema): Schema[] {
	const branches = schema.anyOf ?? schema.oneOf;
	return Array.isArray(branches) ? branches.filter(isSchema) : [];
}

function acceptsNull(schema: Schema): boolean {
	const { type } = schema;
	if (type === "null" || (Array.isArray(type) && type.includes("null"))) return true;
	const branches = branchesOf(schema);
	if (branches.length > 0) return branches.some(acceptsNull);
	if (Array.isArray(schema.enum)) return schema.enum.includes(null);
	if ("const" in schema) return schema.const === null;
	return type === undefined;
}

function orNull(schema: Schema): Schema {
	if (typeof schema.type === "string" && !("enum" in schema) && !("const" in schema))
		return { ...schema, type: [schema.type, "null"] };
	const { description, ...rest } = schema;
	return { anyOf: [rest, { type: "null" }], ...(description === undefined ? {} : { description }) };
}

/** Models fill all fields. */
export function nullableOptionals(schema: Schema): Schema {
	const out: Schema = { ...schema };
	if (isSchema(schema.items)) out.items = nullableOptionals(schema.items);
	for (const key of ["anyOf", "oneOf"]) {
		const branches = schema[key];
		if (Array.isArray(branches))
			out[key] = branches.map((branch) => (isSchema(branch) ? nullableOptionals(branch) : branch));
	}
	if (!isSchema(schema.properties)) return out;
	const required = requiredOf(schema);
	out.properties = Object.fromEntries(
		Object.entries(schema.properties).map(([key, field]) => {
			if (!isSchema(field)) return [key, field];
			const inner = nullableOptionals(field);
			return [key, required.has(key) || acceptsNull(inner) ? inner : orNull(inner)];
		}),
	);
	out.required = Object.keys(schema.properties);
	return out;
}

/** Trials a value's unions and references may spend. */
const MAX_TRIALS = 10_000;

const DEFS = "#/$defs/";

/** Unions and references followed at one value. */
const MAX_HOPS = 64;

/** Drops nulls a model may send for an absent field. A union keeps a value it holds as sent, else drops them as the first branch by which it then holds. `schema` is normalized. */
export function withoutNulls(schema: Schema, value: unknown): unknown {
	const defs = schema["$defs"];
	let trials = MAX_TRIALS;
	const strip = (node: Schema, value: unknown, hops: number, depth: number): unknown => {
		if (depth > MAX_VALIDATE_DEPTH) return value;
		const ref = node["$ref"];
		const branches = typeof ref === "string" || isSchema(node.properties) ? [] : branchesOf(node);
		if (typeof ref === "string" || branches.length > 0) {
			if (hops >= MAX_HOPS) return value;
			if (typeof ref === "string") {
				const name = ref.startsWith(DEFS) ? ref.slice(DEFS.length) : undefined;
				const target =
					name !== undefined && isSchema(defs) && Object.hasOwn(defs, name) ? defs[name] : undefined;
				return isSchema(target) ? strip(target, value, hops + 1, depth + 1) : value;
			}
			const rooted = defs === undefined ? node : { ...node, $defs: defs };
			const holds = (held: unknown) => validate(rooted as Json, held as Json).length === 0;
			if (trials === 0) return value;
			trials--;
			if (holds(value)) return value;
			for (const branch of branches) {
				if (trials === 0) return value;
				trials--;
				const held = strip(branch, value, hops + 1, depth + 1);
				if (holds(held)) return held;
			}
			return value;
		}
		if (Array.isArray(value)) {
			const { items } = node;
			return isSchema(items) ? value.map((each) => strip(items, each, 0, depth + 1)) : value;
		}
		if (!isSchema(value) || !isSchema(node.properties)) return value;
		const properties = node.properties;
		const required = requiredOf(node);
		// Preserve own `__proto__` keys.
		return Object.fromEntries(
			Object.entries(value).flatMap(([key, field]) => {
				const inner = Object.hasOwn(properties, key) ? properties[key] : undefined;
				if (!isSchema(inner)) return [[key, field]];
				if (field === null && !required.has(key) && !acceptsNull(inner)) return [];
				return [[key, strip(inner, field, 0, depth + 1)]];
			}),
		);
	};
	return strip(schema, value, 0, 0);
}

/** Hosts refuse them; the answer is checked against them. */
const BOUNDS = [
	"minLength",
	"maxLength",
	"pattern",
	"minimum",
	"maximum",
	"exclusiveMinimum",
	"exclusiveMaximum",
	"multipleOf",
	"minItems",
	"maxItems",
];

/** Closes objects, uses `anyOf`; undefined for what strict mode cannot carry: a reference, a tuple, `allOf`, an open object, an optional field. */
function closed(schema: Schema): Schema | undefined {
	for (const key of ["$ref", "$defs", "prefixItems", "allOf"]) if (key in schema) return undefined;
	if (isSchema(schema.additionalProperties)) return undefined;
	const object = schema.type === "object" || (Array.isArray(schema.type) && schema.type.includes("object"));
	if (object && !isSchema(schema.properties) && schema.additionalProperties !== false) return undefined;
	const required = requiredOf(schema);
	const properties = isSchema(schema.properties) ? schema.properties : {};
	if (Object.keys(properties).some((key) => !required.has(key))) return undefined;
	const out: Schema = { ...schema };
	for (const key of BOUNDS) delete out[key];
	if (isSchema(schema.items)) {
		const items = closed(schema.items);
		if (items === undefined) return undefined;
		out.items = items;
	}
	const branches = branchesOf(schema);
	if (branches.length > 0) {
		delete out.oneOf;
		const held = branches.map(closed);
		if (held.includes(undefined)) return undefined;
		out.anyOf = held;
	}
	if (isSchema(schema.properties)) {
		const fields: [string, unknown][] = [];
		for (const [key, field] of Object.entries(schema.properties)) {
			const held = isSchema(field) ? closed(field) : field;
			if (held === undefined) return undefined;
			fields.push([key, held]);
		}
		out.properties = Object.fromEntries(fields);
		out.additionalProperties = false;
	}
	return out;
}

/** What a strict `json_schema` sends, or undefined when strict mode cannot carry it: the schema then goes in the prompt. */
export function strictSchema(schema: Schema): Schema | undefined {
	// Hosts take an object at the root.
	if (schema.type !== "object" || branchesOf(schema).length > 0) return undefined;
	const held = closed(schema);
	return held === undefined ? undefined : cleanSchema(held);
}
