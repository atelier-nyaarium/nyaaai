// What each entry kind answers. A rule that relates kinds stays code, and its column says `special`.

import type { KnownEntry } from "@nyaaai/contract/shapes/thread";

////////////////////////////////
//  Interfaces & Types

export type Kind = KnownEntry["kind"];

export type EntryOf<K extends Kind> = Extract<KnownEntry, { kind: K }>;

export const BRANCH_RULES = ["keep", "drop", "boundOnly", "special"] as const;
export type BranchRule = (typeof BRANCH_RULES)[number];

export const APPLY_RULES = ["openRun", "anyRun", "none", "special"] as const;
export type ApplyRule = (typeof APPLY_RULES)[number];

export const SHOWN_RULES = ["row", "hidden", "special"] as const;
export type ShownRule = (typeof SHOWN_RULES)[number];

export interface KindRules {
	/** A damaged one blocks a new run. */
	blocksRun: boolean;
	/** Reaches the model. */
	sent: boolean;
	/** Counts toward spend. */
	spend: boolean;
	/** A summary's own ask passes it on as a row. */
	carried: boolean;
	/** A branch keeps it when above its row, never, when above and bound, or by code. */
	branch: BranchRule;
	/** The run its event names must be open, must exist, is not checked, or code decides. */
	apply: ApplyRule;
	/** Holds slots. */
	slots: boolean;
	/** Shown in place, never, or placed by code. */
	shown: ShownRule;
	/** Paid after its run, so never its run's last row. */
	trails: boolean;
}

type NamedColumn = { [C in keyof KindRules]: KindRules[C] extends string ? C : never }[keyof KindRules];

/** Kinds whose `column` holds `value`. */
export type KindsWhere<C extends keyof KindRules, V extends KindRules[C]> = {
	[K in Kind]: (typeof KIND_RULES)[K][C] extends V ? K : never;
}[Kind];

////////////////////////////////
//  Constants

/** Each named column's values, in order. */
export const RULE_VALUES = {
	branch: BRANCH_RULES,
	apply: APPLY_RULES,
	shown: SHOWN_RULES,
} as const satisfies { [C in NamedColumn]: readonly KindRules[C][] };

/** Raw and damaged entries. */
export const RAW_RULES = {
	blocksRun: false,
	sent: false,
	spend: false,
	carried: false,
	branch: "keep",
	apply: "none",
	slots: false,
	shown: "row",
	trails: false,
} as const satisfies KindRules;

export const KIND_RULES = {
	message: {
		blocksRun: true,
		sent: true,
		spend: false,
		carried: false,
		branch: "boundOnly",
		apply: "none",
		slots: true,
		shown: "row",
		trails: false,
	},
	step: {
		blocksRun: true,
		sent: true,
		spend: true,
		carried: false,
		branch: "keep",
		apply: "openRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	usage: {
		blocksRun: false,
		sent: false,
		spend: true,
		carried: true,
		branch: "special",
		apply: "special",
		slots: false,
		shown: "row",
		trails: true,
	},
	turnEnd: {
		blocksRun: false,
		sent: false,
		spend: false,
		carried: false,
		branch: "keep",
		apply: "openRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	notice: {
		blocksRun: false,
		sent: false,
		spend: false,
		carried: false,
		branch: "keep",
		apply: "openRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	skipped: {
		blocksRun: false,
		sent: false,
		spend: false,
		carried: true,
		branch: "keep",
		apply: "openRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	summary: {
		blocksRun: true,
		sent: true,
		spend: true,
		carried: false,
		branch: "special",
		apply: "openRun",
		slots: false,
		shown: "special",
		trails: false,
	},
	rotation: {
		blocksRun: true,
		sent: false,
		spend: false,
		carried: false,
		branch: "keep",
		apply: "openRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	restoredRead: {
		blocksRun: true,
		sent: true,
		spend: false,
		carried: false,
		branch: "special",
		apply: "special",
		slots: false,
		shown: "row",
		trails: false,
	},
	rewind: {
		blocksRun: true,
		sent: false,
		spend: false,
		carried: false,
		branch: "drop",
		apply: "none",
		slots: true,
		shown: "row",
		trails: false,
	},
	frontSent: {
		blocksRun: false,
		sent: false,
		spend: false,
		carried: false,
		branch: "drop",
		apply: "openRun",
		slots: false,
		shown: "hidden",
		trails: false,
	},
	custom: {
		blocksRun: false,
		sent: false,
		spend: false,
		carried: false,
		branch: "keep",
		apply: "anyRun",
		slots: false,
		shown: "row",
		trails: false,
	},
	damaged: RAW_RULES,
} as const satisfies Record<Kind, KindRules>;
