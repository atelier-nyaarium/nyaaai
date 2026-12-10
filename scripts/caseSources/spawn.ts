// Spawn cases: one child process, signalled as a group.

import type { CaseSource } from "../caseAdapter";

export const spawnCases: CaseSource[] = [
	{
		kind: "spawn.run",
		name: "exit-code",
		input: { command: "echo out; echo err >&2; exit 3", lifeline: false },
	},
	{
		kind: "spawn.run",
		name: "stdin",
		input: { command: "cat", stdin: "caf\u{e9} \u{1F642}\n", lifeline: false },
	},
	{
		kind: "spawn.run",
		name: "missing-program",
		input: { command: "/no/such/program", program: "/no/such/program", lifeline: false },
	},
	{
		kind: "spawn.run",
		name: "stop-term",
		input: { command: "sleep 30", lifeline: false, stop: { afterMs: 100, graceMs: 500 } },
	},
	{
		kind: "spawn.run",
		name: "stop-kill",
		input: { command: "trap '' TERM; sleep 30", lifeline: false, stop: { afterMs: 100, graceMs: 200 } },
	},
	{
		kind: "spawn.run",
		name: "background-child",
		input: { command: "sleep 30 & echo $!", lifeline: false },
	},
	{
		kind: "spawn.run",
		name: "lifeline-no-stdin",
		input: { command: "cat; echo end", lifeline: true },
	},
	{
		kind: "spawn.run",
		name: "outside-output",
		input: { command: "setsid sleep 4 & sleep 0.2; echo left", lifeline: false },
	},
];
