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
			cap: 10,
			steps: [
				// one, line feed, two, line feed, three, line feed, four, line feed
				{ push: "out", bytes: [0x6f, 0x6e, 0x65, 0x0a] },
				{ push: "out", bytes: [0x74, 0x77, 0x6f, 0x0a] },
				{ push: "out", bytes: [0x74, 0x68, 0x72, 0x65, 0x65, 0x0a] },
				{ push: "out", bytes: [0x66, 0x6f, 0x75, 0x72, 0x0a] },
				// Behind the kept text.
				{ read: 2, max: 1000 },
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
	{
		kind: "spool.run",
		name: "cap-line-end",
		input: {
			cap: 3,
			steps: [
				// ab, line feed, cd, line feed
				{ push: "out", bytes: [0x61, 0x62, 0x0a, 0x63, 0x64, 0x0a] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cut-line-end-kept",
		input: {
			cap: 3,
			steps: [
				// a, line feed, bcd, line feed
				{ push: "out", bytes: [0x61, 0x0a, 0x62, 0x63, 0x64, 0x0a] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cut-character",
		input: {
			cap: 3,
			steps: [
				// a, two-byte character, b, c
				{ push: "out", bytes: [0x61, 0xc3, 0xa9, 0x62, 0x63] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cut-line-continued",
		input: {
			cap: 3,
			steps: [
				// abc, then def: one line over the cap
				{ push: "out", bytes: [0x61, 0x62, 0x63] },
				{ push: "out", bytes: [0x64, 0x65, 0x66] },
				{ read: 0, max: 1000 },
				// x, line feed, yz, line feed
				{ push: "out", bytes: [0x78, 0x0a, 0x79, 0x7a, 0x0a] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "cap-cut-line",
		input: {
			cap: 10,
			steps: [
				// abc, line feed, def
				{ push: "out", bytes: [0x61, 0x62, 0x63, 0x0a, 0x64, 0x65, 0x66] },
				{ read: 0, max: 1000 },
				// ghijklmnop
				{ push: "out", bytes: [0x67, 0x68, 0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, 0x70] },
				{ read: 0, max: 1000 },
				// x, line feed
				{ push: "out", bytes: [0x78, 0x0a] },
				{ read: 0, max: 1000 },
				// yz, line feed
				{ push: "out", bytes: [0x79, 0x7a, 0x0a] },
				{ read: 0, max: 1000 },
			],
		},
	},
	{
		kind: "spool.run",
		name: "unfinished-line",
		input: {
			cap: 1000,
			steps: [
				// one, line feed, two
				{ push: "out", bytes: [0x6f, 0x6e, 0x65, 0x0a, 0x74, 0x77, 0x6f] },
				{ read: 0, max: 1000 },
				{ push: "out", bytes: [0x0a] },
				{ read: 0, max: 1000 },
			],
		},
	},
];
