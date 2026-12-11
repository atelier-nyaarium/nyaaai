// Which skills a thread's record holds loaded.

import { roundHalfUp } from "@nyaaai/contract/number";
import type { SkillSeen } from "@nyaaai/contract/shapes/sources";
import type { Thread } from "@nyaaai/contract/shapes/thread";
import { knownEntries, rewoundRuns } from "../thread/entries";

////////////////////////////////
//  Constants

const SKILL_KEY = "skill:";

////////////////////////////////
//  Functions

/** The `resource` key of a skill's load, and of its item at the top. */
export const skillKey = (name: string): string => `${SKILL_KEY}${name}`;

/**
 * Skills loaded and not dropped since, in the order of each one's last load.
 * A load in a rewound run counts for nothing, and so does a summary a rewind voids.
 */
export function loadedSkills(thread: Thread): string[] {
	const rewound = rewoundRuns(thread);
	const loaded = new Set<string>();
	for (const entry of knownEntries(thread)) {
		if (entry.kind === "summary") {
			if (entry.covers.affectedRuns.some((run) => rewound.has(run))) continue;
			for (const skill of entry.dropped ?? []) loaded.delete(skill);
			continue;
		}
		if (entry.kind !== "step" || rewound.has(entry.runId)) continue;
		for (const part of entry.parts) {
			if (part.kind !== "call" || part.result?.isError !== false) continue;
			if (part.effect?.kind !== "resource" || !part.effect.key.startsWith(SKILL_KEY)) continue;
			const skill = part.effect.key.slice(SKILL_KEY.length);
			loaded.delete(skill);
			loaded.add(skill);
		}
	}
	return [...loaded];
}

/**
 * The tokens since the skill's text last appeared, and the window; undefined when it is not
 * loaded. A load marks the request's size at that step, and a summary that keeps the skill puts
 * it back at the top. A load in a rewound run counts for nothing, and so does a summary a rewind
 * voids.
 */
export function skillSeen(thread: Thread, name: string, window: number): SkillSeen | undefined {
	const rewound = rewoundRuns(thread);
	const key = skillKey(name);
	let now = 0;
	let mark: number | undefined;
	for (const entry of knownEntries(thread)) {
		if (entry.kind === "summary") {
			if (entry.covers.affectedRuns.some((run) => rewound.has(run))) continue;
			if (mark === undefined) continue;
			mark = (entry.dropped ?? []).includes(name) ? undefined : 0;
			continue;
		}
		if (entry.kind !== "step" || rewound.has(entry.runId)) continue;
		if (entry.tokens !== undefined) now = entry.tokens.input + entry.tokens.output;
		for (const part of entry.parts) {
			if (part.kind !== "call" || part.result?.isError !== false) continue;
			if (part.effect?.kind !== "resource" || part.effect.key !== key) continue;
			mark = now;
		}
	}
	if (mark === undefined) return undefined;
	return { after: roundHalfUp(Math.max(0, now - mark)), window };
}
