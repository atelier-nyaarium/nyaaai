// Spool cases: capped output read by cursor.

import type { CaseSource } from "../caseAdapter";

export const spoolCases: CaseSource[] = [
	{
		kind: "spool.run",
		name: "streams",
		input: {
			cap: 1000,
			steps: [
				{ push: "out", bytes: [0x61, 0x62] },
				{ push: "out", bytes: [0x63, 0x64] },
				{ push: "err", bytes: [0x78, 0x79] },
				{ push: "out", bytes: [0x65, 0x66] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cursor",
		input: {
			cap: 1000,
			steps: [
				// hello
				{ push: "out", bytes: [0x68, 0x65, 0x6c, 0x6c, 0x6f] },
				{ read: 2, max: 1000 },
				{ read: 5, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cap-head",
		input: {
			cap: 3,
			steps: [
				// abcdef
				{ push: "out", bytes: [0x61, 0x62, 0x63, 0x64, 0x65, 0x66] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cap-character",
		input: {
			cap: 5,
			steps: [
				// ab, four-byte character, cd
				{ push: "out", bytes: [0x61, 0x62, 0xf0, 0x9f, 0x98, 0x80, 0x63, 0x64] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "split-character",
		input: {
			cap: 1000,
			steps: [
				// Two-byte character, one byte each.
				{ push: "out", bytes: [0xc3] },
				{ push: "out", bytes: [0xa9] },
				// Four-byte character, two bytes each.
				{ push: "out", bytes: [0xf0, 0x9f] },
				{ push: "out", bytes: [0x98, 0x80] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "invalid",
		input: {
			cap: 1000,
			steps: [
				{ push: "out", bytes: [0xff] },
				{ read: 0, max: 1000 },
				// An unfinished four-byte character.
				{ push: "out", bytes: [0xe2, 0x82] },
				{ finish: "out" },
				{ read: 3, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "max-small",
		input: {
			cap: 1000,
			steps: [
				{ push: "out", bytes: [0xf0, 0x9f, 0x98, 0x80] },
				{ read: 0, max: 1 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "max-inside",
		input: {
			cap: 1000,
			steps: [
				// ab, four-byte character
				{ push: "out", bytes: [0x61, 0x62, 0xf0, 0x9f, 0x98, 0x80] },
				{ read: 0, max: 5 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cursor-inside",
		input: {
			cap: 1000,
			steps: [
				// four-byte character, a
				{ push: "out", bytes: [0xf0, 0x9f, 0x98, 0x80, 0x61] },
				{ read: 2, max: 1000 },
			],
		},
	},
];
