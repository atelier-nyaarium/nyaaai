// Agent modes: what the held skills name, the skills one keeps at the top, and its notice.

import { compareText, sortedTexts } from "@nyaaai/contract/order";
import type { AgentMode } from "@nyaaai/contract/shapes/conversation";
import type { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import type { HeldSkill } from "@nyaaai/contract/shapes/sources";
import { skillKey } from "./loaded";
import { type HeldTextPort, skillText } from "./pack";

////////////////////////////////
//  Interfaces & Types

/** What an agent in a mode is opened with. */
export interface ModeParts {
	/** Its conversation's `mode` option. */
	mode: AgentMode;
	/** Its skills' items. No summary is offered one to drop. */
	kept: PinnedItem[];
	/** Their names, for the skills pack's `kept` port. */
	skills: string[];
}

////////////////////////////////
//  Functions

/** Every mode a held skill names, sorted. */
export function agentModes(skills: readonly HeldSkill[]): string[] {
	return sortedTexts([...new Set(skills.flatMap((skill) => skill.modes ?? []))]);
}

/**
 * A mode's parts, from its skills in name order.
 * A skill whose text no longer reads gives neither an item nor notice lines.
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

/** A top's items: the mode's, then the loaded ones the mode does not keep. */
export function modeTop(kept: readonly PinnedItem[], loaded: readonly PinnedItem[]): PinnedItem[] {
	const keys = new Set(kept.map((item) => item.key));
	return [...kept, ...loaded.filter((item) => !keys.has(item.key))];
}
