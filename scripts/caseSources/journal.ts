// Journal cases: records of launched trees.

import type { CaseSource } from "../caseAdapter";

const OWNER = { ownerId: "me", pid: 100, created: "c0", generation: 7 };

const OTHER = { ownerId: "other", pid: 200, created: "c1", generation: 1 };

const LIVE = { ownerId: "live", pid: 300, created: "c2", generation: 1 };

const UNKNOWN = { ownerId: "unknown", pid: 400, created: "c3", generation: 2 };

const STAMPS = { "4321": "s4321" };

export const journalCases: CaseSource[] = [
	{
		kind: "journal.run",
		name: "reserve-bind-retire",
		input: {
			owner: OWNER,
			records: [],
			finder: { finds: [{ kill: [], keep: [] }], stamps: STAMPS },
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "retire-kills-orphan",
		input: {
			owner: OWNER,
			records: [],
			finder: {
				finds: [
					{ kill: [4321], keep: ["me.7.case-1"] },
					{ kill: [], keep: [] },
				],
				stamps: STAMPS,
			},
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "retire-keeps-running",
		input: {
			owner: OWNER,
			records: [],
			finder: {
				finds: [
					{ kill: [4321], keep: ["me.7.case-1"] },
					{ kill: [], keep: ["me.7.case-1"] },
				],
				stamps: STAMPS,
			},
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "retire-keeps-unkillable",
		input: {
			owner: OWNER,
			records: [],
			finder: { finds: [{ kill: [], keep: ["me.7.case-1"] }], stamps: STAMPS },
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "retire-no-scan",
		input: {
			owner: OWNER,
			records: [],
			finder: { finds: ["none"], stamps: STAMPS },
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "retire-no-finder",
		input: {
			owner: OWNER,
			records: [],
			finder: null,
			liveness: {},
			steps: [{ reserve: true }, { bind: 1, pid: 4321 }, { retire: 1 }],
		},
	},
	{
		kind: "journal.run",
		name: "sweep-dead-owner",
		input: {
			owner: OWNER,
			records: [{ marker: "other.1.old", pid: 5000, created: "s5000", owner: OTHER }],
			finder: {
				finds: [
					{ kill: [5000], keep: ["other.1.old"] },
					{ kill: [], keep: [] },
				],
				stamps: {},
			},
			liveness: { "other.1": "dead" },
			steps: [{ sweep: true }],
		},
	},
	{
		kind: "journal.run",
		name: "sweep-live-and-unknown",
		input: {
			owner: OWNER,
			records: [
				{ marker: "live.1.a", pid: 5001, owner: LIVE },
				{ marker: "unknown.2.b", pid: 5002, owner: UNKNOWN },
			],
			finder: { finds: [], stamps: {} },
			liveness: { "live.1": "live", "unknown.2": "unknown" },
			steps: [{ sweep: true }],
		},
	},
	{
		kind: "journal.run",
		name: "sweep-own",
		input: {
			owner: OWNER,
			records: [{ marker: "me.7.mine", pid: 5003, created: "s5003", owner: OWNER }],
			finder: { finds: [], stamps: {} },
			liveness: { "me.7": "dead" },
			steps: [{ sweep: true }],
		},
	},
	{
		kind: "journal.run",
		name: "sweep-unreadable",
		input: {
			owner: OWNER,
			records: [{ marker: "other.1.old", pid: 5000, created: "s5000", owner: OTHER }],
			finder: { finds: [], stamps: {} },
			liveness: { "other.1": "dead" },
			storeFails: true,
			steps: [{ sweep: true }],
		},
	},
];
