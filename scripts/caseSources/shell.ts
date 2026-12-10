// Shell line and job cases.

import type { CaseSource } from "../caseAdapter";

const LINES = 'i=0; while [ $i -lt 60 ]; do echo "line $i"; i=$((i+1)); done';

const MANY = 'i=0; while [ $i -lt 1000 ]; do echo "line $i"; i=$((i+1)); done';

const READ = 'i=0; while [ $i -lt 30 ]; do echo "line $i"; i=$((i+1)); done';

const LONG = "x".repeat(2500);

const WIDE = `${"a".repeat(1000)}needle${"b".repeat(2000)}`;

const PAIRED = `${"\u{1F600}".repeat(1000)}aneedle${"b".repeat(1600)}`;

/** A job's run before another call. */
const start = (command: string, owner = "case", wait?: number, interactive?: true) => ({
	tool: "run_command",
	input: {
		command,
		...(wait === undefined ? {} : { wait }),
		...(interactive === undefined ? {} : { interactive }),
	},
	caller: owner,
});

const read = (job: string, extra: Record<string, unknown> = {}, owner = "case") => ({
	tool: "read_job",
	input: { job, ...extra },
	caller: owner,
});

export const shellCases: CaseSource[] = [
	{
		kind: "shell.line",
		name: "plain",
		input: { program: "/opt/bin/tool", args: ["--resume", "a1-b2", "x/y:z@1.0"] },
	},
	{
		kind: "shell.line",
		name: "quoted",
		input: {
			program: "/my tools/it's",
			args: ["", "a b", "$HOME", "`id`", "a\nb", "~", "caf\u{e9}", '"', "a=b", "*", "\u{1F600}"],
			cwd: "/a folder",
		},
	},
	{ kind: "shell.line", name: "dashed-folder", input: { program: "tool", args: [], cwd: "-weird" } },
	{ kind: "shell.find", name: "found", input: { path: "$TMP/bin/", executable: true } },
	{ kind: "shell.find", name: "missing", input: { path: "$TMP/bin", executable: false } },
	{ kind: "shell.find", name: "relative", input: { path: "bin:$TMP/bin", executable: true } },
	{ kind: "shell.find", name: "no-path", input: { path: "", executable: false } },
	{ kind: "shell.descriptors", name: "listings", input: {} },
	{ kind: "shell.refusals", name: "all", input: { job: "case-1", count: 2 } },
	{
		kind: "shell.jobEnded",
		name: "each-end",
		input: {
			jobs: [
				{
					id: "a",
					command: "echo one",
					startedMs: 1000,
					endedMs: 2000,
					lines: 1,
					end: { how: "exited", code: 0 },
				},
				{
					id: "b",
					command: "echo two",
					startedMs: 1000,
					endedMs: 2000,
					lines: 2,
					end: { how: "exited", code: null },
				},
				{
					id: "c",
					command: "echo three",
					startedMs: 1000,
					endedMs: 2000,
					lines: 3,
					end: { how: "signaled", signal: 9 },
				},
				{ id: "d", command: "echo four", startedMs: 1000, endedMs: 2000, lines: 4, end: { how: "stopped" } },
				{ id: "e", command: "echo five", startedMs: 1000, endedMs: 2000, lines: 5, end: { how: "lost" } },
			],
		},
	},
	{
		kind: "shell.lines",
		name: "short",
		input: {
			text: "alpha\nbravo\ncharlie\ndelta\necho",
			first: 1,
			queries: [
				{ limit: 2 },
				{ offset: 2, limit: 2 },
				{ limit: 1 },
				{ pattern: "e", limit: 10 },
				{ pattern: "^[bd]", mode: "regex", limit: 10 },
				{ limit: 5, room: 20 },
				{ offset: 10, limit: 2 },
			],
		},
	},
	{
		kind: "shell.lines",
		name: "long",
		input: { text: LONG, first: 1, queries: [{ limit: 1 }, { limit: 1, room: 100 }] },
	},
	{
		kind: "shell.lines",
		name: "wide-hit",
		input: { text: WIDE, first: 1, queries: [{ limit: 1, pattern: "needle" }] },
	},
	{
		kind: "shell.lines",
		name: "surrogate",
		input: { text: PAIRED, first: 1, queries: [{ limit: 1, pattern: "needle" }] },
	},
	{
		kind: "shell.lines",
		name: "first-above",
		input: { text: "one\ntwo\nthree", first: 10, queries: [{ limit: 2 }, { offset: 12, limit: 2 }] },
	},
	{ kind: "shell.lines", name: "empty", input: { text: "", first: 1, queries: [{ limit: 3 }] } },
	{
		kind: "shell.pack",
		name: "exit-code",
		input: { tree: [], calls: [start("echo out; sleep 0.2; echo err >&2; exit 3")] },
	},
	{
		kind: "shell.pack",
		name: "unfinished-line",
		input: { tree: [], calls: [start("printf 'no line feed'")] },
	},
	{
		kind: "shell.pack",
		name: "cwd",
		input: {
			tree: [{ path: "sub" }, { path: "a.txt", text: "x" }],
			calls: [
				{ tool: "run_command", input: { command: "echo sub", cwd: "sub" } },
				{ tool: "run_command", input: { command: "echo up", cwd: "../x" } },
				{ tool: "run_command", input: { command: "echo file", cwd: "a.txt" } },
				{ tool: "run_command", input: { command: "echo gone", cwd: "nope" } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "small-room",
		input: { tree: [], calls: [{ ...start(LINES), room: 100 }] },
	},
	{
		kind: "shell.pack",
		name: "read-views",
		input: {
			tree: [],
			calls: [
				start(READ),
				read("case-1", { offset: 5, limit: 3 }),
				read("case-1", { pattern: "line 1" }),
				read("case-1", { pattern: "^line 2[0-9]$", mode: "regex" }),
				read("case-1", { pattern: "/[/", mode: "regex" }),
				read("case-1", { offset: 1000, limit: 5 }),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "big-cap",
		input: { tree: [], jobCaps: { outputBytes: 200 }, calls: [start(MANY)] },
	},
	{
		kind: "shell.pack",
		name: "wait-running",
		input: { tree: [], calls: [start("echo start; sleep 3; echo done", "case", 1), read("case-1", { wait: 10 })] },
	},
	{
		kind: "shell.pack",
		name: "late-reminder",
		input: {
			tree: [],
			calls: [start("sleep 1; echo late", "case", 0), start("sleep 2"), read("case-1")],
		},
	},
	{
		kind: "shell.pack",
		name: "cancel-stop",
		input: {
			tree: [],
			jobCaps: { graceMs: 300 },
			calls: [{ ...start("trap '' TERM; sleep 30"), cancelAfterMs: 300 }, start("sleep 2")],
		},
	},
	{
		kind: "shell.pack",
		name: "stop-cancelled",
		input: {
			tree: [],
			jobCaps: { graceMs: 300 },
			calls: [
				start("trap '' TERM; sleep 30", "case", 0),
				start("sleep 1"),
				{ tool: "stop_job", input: { job: "case-1" }, cancelAfterMs: 100 },
				start("sleep 2"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "long-line-cap",
		input: {
			tree: [],
			jobCaps: { outputBytes: 4096 },
			calls: [start("printf '%06000d' 0; printf '\\n'; echo after"), read("case-1")],
		},
	},
	{
		kind: "shell.pack",
		name: "interactive-name",
		input: {
			tree: [],
			calls: [
				start("printf 'name? '; read a; echo got:$a", "case", 1, true),
				{ tool: "write_job", input: { job: "case-1", text: "x\n", wait: 2 } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "interactive-ended",
		input: {
			tree: [],
			calls: [
				start("cat; echo eof", "case", 0, true),
				{ tool: "write_job", input: { job: "case-1", text: "hi\n", end: true, wait: 2 } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "write-checks",
		input: {
			tree: [],
			calls: [
				start("sleep 30", "case", 0),
				{ tool: "write_job", input: { job: "case-1", text: "x\n" } },
				start("cat; sleep 1", "case", 0, true),
				{ tool: "write_job", input: { job: "case-2", text: "a\n", end: true, wait: 0 } },
				{ tool: "write_job", input: { job: "case-2", text: "b\n" } },
				read("case-2", { wait: 10 }),
				start("cat", "case", 0, true),
				{ tool: "write_job", input: { job: "case-3", text: "c\n", end: true, wait: 2 } },
				{ tool: "write_job", input: { job: "case-3", text: "d\n" } },
				{ tool: "stop_job", input: { job: "case-1" } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "running-cap",
		input: {
			tree: [],
			jobCaps: { running: 1 },
			calls: [
				start("sleep 30", "case", 0),
				start("echo second", "case", 0),
				{ tool: "stop_job", input: { job: "case-1" } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "other-owner",
		input: {
			tree: [],
			calls: [
				start("sleep 30", "a", 0),
				read("case-1", {}, "b"),
				{ tool: "stop_job", input: { job: "case-1" }, caller: "a" },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "unknown-id",
		input: { tree: [], calls: [read("nowhere")] },
	},
	{
		kind: "shell.pack",
		name: "stop-and-list",
		input: {
			tree: [],
			calls: [
				start("sleep 30", "case", 0),
				{ tool: "stop_job", input: { job: "case-1" } },
				{ tool: "list_jobs", input: {} },
			],
		},
	},
];
