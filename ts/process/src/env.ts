// Child environments.

import { sortedTexts } from "@nyaaai/contract/order";
import { asciiUpper } from "@nyaaai/contract/text";

////////////////////////////////
//  Interfaces & Types

export type Env = Readonly<Record<string, string | undefined>>;

////////////////////////////////
//  Functions & Helpers

/** Deny lists ignore case everywhere. */
const deniedBy = (deny: readonly string[]): ((name: string) => boolean) => {
	const denied = new Set(deny.map(asciiUpper));
	return (name) => denied.has(asciiUpper(name));
};

////////////////////////////////
//  Functions

/** The whole environment less `deny`. */
export function shellEnv(base: Env, deny: readonly string[]): Record<string, string> {
	const denied = deniedBy(deny);
	const env: Record<string, string> = {};
	for (const [name, value] of Object.entries(base)) {
		if (value !== undefined && !denied(name)) env[name] = value;
	}
	return env;
}

/** `kept` names, then `extras` over them, less `deny`. Windows names ignore case; the first spelling in text order wins. */
export function cliEnv(
	base: Env,
	kept: readonly string[],
	extras: Readonly<Record<string, string>>,
	deny: readonly string[],
	windows: boolean,
): Record<string, string> {
	const keyOf = (name: string): string => (windows ? asciiUpper(name) : name);
	const held = new Map<string, string>();
	for (const name of sortedTexts(Object.keys(base))) {
		const value = base[name];
		if (value !== undefined && !held.has(keyOf(name))) held.set(keyOf(name), value);
	}
	const env: Record<string, string> = {};
	const seen = new Set<string>();
	for (const name of kept) {
		const value = held.get(keyOf(name));
		if (value === undefined || seen.has(keyOf(name))) continue;
		seen.add(keyOf(name));
		env[name] = value;
	}
	const added = new Set<string>();
	for (const name of sortedTexts(Object.keys(extras))) {
		const key = keyOf(name);
		const value = extras[name];
		if (value === undefined || added.has(key)) continue;
		added.add(key);
		for (const held of Object.keys(env)) if (keyOf(held) === key) delete env[held];
		env[name] = value;
	}
	const denied = deniedBy(deny);
	for (const name of Object.keys(env)) if (denied(name)) delete env[name];
	return env;
}
