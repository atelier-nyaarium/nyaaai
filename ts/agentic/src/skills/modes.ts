// Agent mode skills.

import { compareText, sortedTexts } from "@nyaaai/contract/order";
import type { AgentMode } from "@nyaaai/contract/shapes/conversation";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type { HeldSkill } from "@nyaaai/contract/shapes/sources";
import { skillKey } from "./loaded";
import { type HeldTextPort, skillText } from "./pack";

////////////////////////////////
//  Interfaces & Types

/** Mode-specific conversation parts. */
export interface ModeParts {
	/** Conversation mode. */
	mode: AgentMode;
	/** Mode skills stay pinned. */
	kept: PinnedItem[];
	/** Kept skill names. */
	skills: string[];
}

////////////////////////////////
//  Functions

/** Sorted held-skill modes. */
export function agentModes(skills: readonly HeldSkill[]): string[] {
	return sortedTexts([...new Set(skills.flatMap((skill) => skill.modes ?? []))]);
}

/**
 * Name-sorted skill parts.
 * Unreadable skills add nothing.
 */
export async function modeOf(name: string, skills: readonly HeldSkill[], text: HeldTextPort): Promise<ModeParts> {
	const parts: ModeParts = { mode: { name, lines: [] }, kept: [], skills: [] };
	const joined = skills.filter((skill) => skill.modes?.includes(name) === true);
	for (const skill of joined.sort((left, right) => compareText(left.name, right.name))) {
		const read = await skillText(text, skill);
		if (read === undefined) continue;
		parts.kept.push({ key: skillKey(skill.name), lines: [read] });
		parts.skills.push(skill.name);
		parts.mode.lines.push(...(skill.notice ?? []));
	}
	return parts;
}

/** Mode skills first. */
export function modeTop(kept: readonly PinnedItem[], loaded: readonly PinnedItem[]): PinnedItem[] {
	const keys = new Set(kept.map((item) => item.key));
	return [...kept, ...loaded.filter((item) => !keys.has(item.key))];
}
