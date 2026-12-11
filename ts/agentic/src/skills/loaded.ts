// Which skills a thread's record holds loaded.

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
