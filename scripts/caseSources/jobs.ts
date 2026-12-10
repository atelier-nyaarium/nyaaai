// Job manager cases: background commands a host owns.

import type { CaseSource } from "../caseAdapter";

const LINES = 'i=0; while [ $i -lt 30 ]; do echo "line $i"; i=$((i+1)); done';

export const jobsCases: CaseSource[] = [
	{
		kind: "jobs.run",
		name: "start-read",
		input: {
			steps: [
				{ start: { owner: "a", command: 'echo "$CASE_MARKER"' } },
				{ wait: "case-1" },
				{ read: "case-1", cursor: 0, max: 1000 },
				{ read: "case-1", cursor: 3, max: 1000 },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "stop-running",
		input: {
			steps: [{ start: { owner: "a", command: "sleep 30" } }, { stop: "case-1" }],
		},
	},
	{
		kind: "jobs.run",
		name: "running-cap",
		input: {
			caps: { running: 2 },
			steps: [
				{ start: { owner: "a", command: "sleep 30" } },
				{ start: { owner: "a", command: "sleep 30" } },
				{ start: { owner: "a", command: "sleep 30" } },
				{ start: { owner: "b", command: "sleep 30" } },
				{ stop: "case-1" },
				{ stop: "case-2" },
				{ stop: "case-3" },
				{ dispose: true },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "ended-cap",
		input: {
			caps: { ended: 2 },
			steps: [
				{ start: { owner: "a", command: "echo one" } },
				{ wait: "case-1" },
				{ start: { owner: "a", command: "echo two" } },
				{ wait: "case-2" },
				{ start: { owner: "a", command: "echo three" } },
				{ wait: "case-3" },
				{ list: "a" },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "output-cap",
		input: {
			caps: { outputBytes: 60 },
			steps: [
				{ start: { owner: "a", command: LINES } },
				{ wait: "case-1" },
				{ read: "case-1", cursor: 0, max: 1000 },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "stopWhere-dispose",
		input: {
			steps: [
				{ start: { owner: "a", command: "sleep 30" } },
				{ start: { owner: "b", command: "sleep 30" } },
				{ stopWhere: "a" },
				{ list: "a" },
				{ get: "case-2" },
				{ dispose: true },
				{ start: { owner: "a", command: "echo hi" } },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "journal-fails",
		input: {
			journalFails: true,
			steps: [{ start: { owner: "a", command: "echo hi" } }, { dispose: true }],
		},
	},
	{
		kind: "jobs.run",
		name: "unknown-ids",
		input: {
			steps: [{ get: "nowhere" }, { stop: "nowhere" }, { dispose: true }],
		},
	},
	{
		kind: "jobs.run",
		name: "cat-input",
		input: {
			steps: [
				{ start: { owner: "a", command: "cat", stdin: "pipe" } },
				// one, line feed, two, line feed
				{ write: "case-1", text: "one\ntwo\n" },
				{ closeInput: "case-1" },
				{ wait: "case-1" },
				{ output: "case-1" },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "write-no-pipe",
		input: {
			steps: [
				{ start: { owner: "a", command: "sleep 30" } },
				{ write: "case-1", text: "hi" },
				{ closeInput: "case-1" },
				{ stop: "case-1" },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "write-after-close",
		input: {
			steps: [
				{ start: { owner: "a", command: "cat", stdin: "pipe" } },
				{ write: "case-1", text: "held\n" },
				{ closeInput: "case-1" },
				{ write: "case-1", text: "late\n" },
				{ wait: "case-1" },
				{ output: "case-1" },
			],
		},
	},
	{
		kind: "jobs.run",
		name: "output-cap-lines",
		input: {
			caps: { outputBytes: 20 },
			steps: [
				{ start: { owner: "a", command: "i=0; while [ $i -lt 20 ]; do echo $i; i=$((i+1)); done" } },
				{ wait: "case-1" },
				{ output: "case-1" },
			],
		},
	},
];
