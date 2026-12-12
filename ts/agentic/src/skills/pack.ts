// The skills a conversation may load, and the tool that loads one.

import { neutralizeMarkup, reminderBlock } from "@nyaaai/contract/reminder";
import type { AgentMode, PromptSection } from "@nyaaai/contract/shapes/conversation";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import {
	type HeldSkill,
	LoadSkillInput,
	LoadSkillOutput,
	type Lock,
	type SkillSeen,
	type StoreCaps,
} from "@nyaaai/contract/shapes/sources";
import type { Thread } from "@nyaaai/contract/shapes/thread";
import type { ToolFailure } from "@nyaaai/contract/shapes/tool";
import { collapseSpace, headOf, strictUtf8, trimText } from "@nyaaai/contract/text";
import type { Folder } from "@nyaaai/process/folder";
import {
	skillsAlreadyLoaded,
	skillsAlreadyLoadedFix,
	skillsListing,
	skillsLoaded,
	skillsLoadSkill,
	skillsNoFilesFix,
	skillsOtherFiles,
	skillsUnknown,
	skillsUnknownFile,
	skillsUnknownFileFix,
	skillsUnknownFix,
	skillsUnreadable,
	skillsUnreadableFix,
} from "../prompts";
import { moded, readSkill, SKILL_FILE } from "../sources/parse";
import { review } from "../sources/review";
import { heldNow, STORE_CAPS } from "../sources/store";
import { declared } from "../tools/declare";
import type { Invocation, Ran, Tool } from "../tools/tool";
import { loadedSkills, skillKey } from "./loaded";

////////////////////////////////
//  Interfaces & Types

/** A held file's text. Undefined: gone, changed since its approval, or no text. */
export type HeldTextPort = (hash: string, file: string) => Promise<string | undefined>;

/** `C` is host context. */
export interface SkillsPorts<C> {
	/** The skills the caller's listing names. */
	skills(context: C): readonly HeldSkill[];
	text: HeldTextPort;
	/** Where the caller's context last held the skill's text. Undefined: not loaded. */
	loaded(name: string, context: C): SkillSeen | undefined;
	/** Takes a loaded skill's item for the caller's top. */
	pin(item: PinnedItem, context: C): void;
	/** The caller's agent mode. */
	mode?(context: C): AgentMode | undefined;
}

////////////////////////////////
//  Constants

/** Characters of a description the listing shows. */
export const DESCRIPTION_CHARS = 1024;

/** A loaded skill within this part of the window from its end is refused; one further back loads again. */
export const RECENT_PARTS = 5;

const FIELD_TEXTS = {
	name: "The skill to load.",
	file: "Optional. One of the skill's other files. Reads that file.",
} as const;

const failure = (code: string, message: string, fix: string): ToolFailure => ({ code, message, fix });

const quoted = (names: readonly string[]): string => names.map((name) => `\`${name}\``).join(", ");

export const SKILL_REFUSALS = {
	unknown: (name: string) => failure("unknownSkill", skillsUnknown({ name }), skillsUnknownFix),
	loaded: (name: string) => failure("alreadyLoaded", skillsAlreadyLoaded({ name }), skillsAlreadyLoadedFix),
	unreadable: (name: string) => failure("unreadable", skillsUnreadable({ name }), skillsUnreadableFix),
	unknownFile: (name: string, file: string, files: readonly string[]) =>
		failure(
			"unknownFile",
			skillsUnknownFile({ name, file }),
			files.length === 0 ? skillsNoFilesFix : skillsUnknownFileFix({ files: quoted(files) }),
		),
} as const;

export const SKILL_DESCRIPTORS = {
	load_skill: declared("load_skill", skillsLoadSkill, LoadSkillInput, LoadSkillOutput, FIELD_TEXTS, {
		readOnly: true,
	}),
} as const;

////////////////////////////////
//  Functions & Helpers

/** The section that lists the skills. Undefined with none to list. */
export function skillsSection(skills: readonly HeldSkill[]): PromptSection | undefined {
	if (skills.length === 0) return undefined;
	const rows = skills.map(({ name, description }) => {
		const told = headOf(collapseSpace(description ?? ""), DESCRIPTION_CHARS);
		return told === "" ? `- \`${name}\`` : `- \`${name}\`: ${told}`;
	});
	return { title: "Skills", body: skillsListing({ skills: rows.join("\n") }) };
}

/** A loaded skill as the top holds it: its text, whole. */
export const skillItem = (name: string, text: string): PinnedItem => ({
	key: skillKey(name),
	lines: [text],
	skill: name,
});

/** A held file's text, once its folder still hashes to its name. */
export async function heldText(
	store: Folder,
	hash: string,
	file: string,
	caps: StoreCaps = STORE_CAPS,
): Promise<string | undefined> {
	const held = await heldNow(store, hash, caps);
	if (held === undefined || held.hash !== hash || !held.files.includes(file)) return undefined;
	const read = await store.read(`${hash}/${file}`, caps.fileBytes);
	return read.ok ? strictUtf8(read.bytes) : undefined;
}

/**
 * The skills of every source's approved content, in the lock's order.
 * One whose header does not read is left out. A name listed already goes under `<source>:<name>`, else it is left out.
 */
export async function heldSkills(store: Folder, lock: Lock, caps: StoreCaps = STORE_CAPS): Promise<HeldSkill[]> {
	const skills = new Map<string, HeldSkill>();
	for (const source of lock.sources) {
		const { current, what } = source;
		if (current === undefined || what === "marketplace") continue;
		const read = await review(store, current, what, source.place, source.name, caps);
		if (!read.ok) continue;
		for (const skill of read.review.skills) {
			if (skill.unreadable === true) continue;
			const name = skills.has(skill.name) ? `${source.name}:${skill.name}` : skill.name;
			if (skills.has(name)) continue;
			skills.set(name, {
				name,
				...(skill.description === undefined ? {} : { description: skill.description }),
				...moded(skill),
				hash: current,
				under: skill.folder === "" ? "" : `skills/${skill.folder}/`,
				files: skill.files.filter((file) => file !== SKILL_FILE),
			});
		}
	}
	return [...skills.values()];
}

/**
 * A held skill's text as a model reads it: below its header, trimmed, a forged block tag rewritten.
 * Undefined: gone, or its header does not read.
 */
export async function skillText(text: HeldTextPort, skill: HeldSkill): Promise<string | undefined> {
	const whole = await text(skill.hash, `${skill.under}${SKILL_FILE}`);
	const read = whole === undefined ? undefined : readSkill(whole);
	return read === undefined ? undefined : neutralizeMarkup(trimText(read.body));
}

/**
 * The items of the skills a record holds loaded, in their order, for a host that opens a thread.
 * One no longer listed, or whose text no longer reads, is left out.
 */
export async function loadedItems(
	thread: Thread,
	skills: readonly HeldSkill[],
	text: HeldTextPort,
): Promise<PinnedItem[]> {
	const items: PinnedItem[] = [];
	for (const name of loadedSkills(thread)) {
		const skill = skills.find((held) => held.name === name);
		const read = skill === undefined ? undefined : await skillText(text, skill);
		if (read !== undefined) items.push(skillItem(name, read));
	}
	return items;
}

export function skillsPack<C>(ports: SkillsPorts<C>): Tool<C>[] {
	const load = async (input: LoadSkillInput, call: Invocation<C>): Promise<Ran> => {
		const { name, file } = input;
		const skill = ports.skills(call.context).find((held) => held.name === name);
		if (skill === undefined) return { ok: false, error: SKILL_REFUSALS.unknown(name) };
		if (file !== undefined) {
			if (!skill.files.includes(file))
				return { ok: false, error: SKILL_REFUSALS.unknownFile(name, file, skill.files) };
			const text = await ports.text(skill.hash, `${skill.under}${file}`);
			return text === undefined
				? { ok: false, error: SKILL_REFUSALS.unreadable(name) }
				: { ok: true, value: text };
		}
		const kept = ports.mode?.(call.context)?.kept ?? [];
		if (kept.some((item) => item.key === skillKey(name))) return { ok: false, error: SKILL_REFUSALS.loaded(name) };
		const seen = ports.loaded(name, call.context);
		// A model weighs a skill's text less the further back it sits.
		if (seen !== undefined && seen.after * RECENT_PARTS < seen.window)
			return { ok: false, error: SKILL_REFUSALS.loaded(name) };
		const text = await skillText(ports.text, skill);
		if (text === undefined) return { ok: false, error: SKILL_REFUSALS.unreadable(name) };
		const others = skill.files.length === 0 ? [] : [skillsOtherFiles({ files: quoted(skill.files) })];
		ports.pin(skillItem(name, text), call.context);
		return {
			ok: true,
			value: `${reminderBlock({ lines: [skillsLoaded, ...others] })}\n${text}`,
			effect: { kind: "resource", key: skillKey(name) },
		};
	};
	return [
		{
			descriptor: SKILL_DESCRIPTORS.load_skill,
			run: (input, call) => load(input as LoadSkillInput, call),
		},
	];
}
