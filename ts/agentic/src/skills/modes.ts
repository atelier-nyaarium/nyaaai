// Agent mode skills.

import { compareText, sortedTexts } from "@nyaaai/contract/order";
import type { AgentMode } from "@nyaaai/contract/shapes/conversation";
import type { HeldSkill } from "@nyaaai/contract/shapes/sources";
import { skillKey } from "./loaded";
import { type HeldTextPort, skillText } from "./pack";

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
export async function modeOf(name: string, skills: readonly HeldSkill[], text: HeldTextPort): Promise<AgentMode> {
	const mode: AgentMode = { name, lines: [], kept: [] };
	const joined = skills.filter((skill) => skill.modes?.includes(name) === true);
	for (const skill of joined.sort((left, right) => compareText(left.name, right.name))) {
		const read = await skillText(text, skill);
		if (read === undefined) continue;
		mode.kept.push({ key: skillKey(skill.name), lines: [read] });
		mode.lines.push(...(skill.notice ?? []));
	}
	return mode;
}
