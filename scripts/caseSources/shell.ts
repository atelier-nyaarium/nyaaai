// Shell line and job cases.

import type { CaseSource } from "../caseAdapter";

const SHORT = "alpha\nbravo\ncharlie\ndelta\necho";

const LINES = 'i=0; while [ $i -lt 60 ]; do echo "line $i"; i=$((i+1)); done';

const MANY = 'i=0; while [ $i -lt 1000 ]; do echo "line $i"; i=$((i+1)); done';

const READ = 'i=0; while [ $i -lt 30 ]; do echo "line $i"; i=$((i+1)); done';

const LONG = "x".repeat(2500);

const WIDE = `${"a".repeat(1000)}needle${"b".repeat(2000)}`;

const PAIRED = `${"\u{1F600}".repeat(1000)}aneedle${"b".repeat(1600)}`;

/** A job's run before another call. */
const start = (command: string, owner = "case", wait?: number) => ({
	tool: "run_command",
	input: {
		command,
		...(wait === undefined ? {} : { wait }),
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
		kind: "shell.lines",
		name: "start",
		input: { text: SHORT, first: 1, start: 2, limit: 2 },
	},
	{
		kind: "shell.lines",
		name: "limit",
		input: { text: SHORT, first: 1, start: 1, limit: 1 },
	},
	{
		kind: "shell.lines",
		name: "pattern",
		input: { text: SHORT, first: 1, start: 1, limit: 10, pattern: "e" },
	},
	{
		kind: "shell.lines",
		name: "regex",
		input: { text: SHORT, first: 1, start: 1, limit: 10, pattern: "^[bd]" },
	},
	{
		kind: "shell.lines",
		name: "pattern-window",
		input: { text: SHORT, first: 1, start: 1, limit: 2, pattern: "e" },
	},
	{
		kind: "shell.lines",
		name: "past-end",
		input: { text: SHORT, first: 1, start: 10, limit: 2 },
	},
	{
		kind: "shell.lines",
		name: "long",
		input: { text: LONG, first: 1, start: 1, limit: 1 },
	},
	{
		kind: "shell.lines",
		name: "wide-hit",
		input: { text: WIDE, first: 1, start: 1, limit: 1, pattern: "needle" },
	},
	{
		kind: "shell.lines",
		name: "surrogate",
		input: { text: PAIRED, first: 1, start: 1, limit: 1, pattern: "needle" },
	},
	{
		kind: "shell.lines",
		name: "first-above",
		input: { text: "one\ntwo\nthree", first: 10, start: 11, limit: 2 },
	},
	{ kind: "shell.lines", name: "empty", input: { text: "", first: 1, start: 1, limit: 3 } },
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
		name: "two-folders",
		input: {
			tree: [
				{ path: "a/one.txt", text: "1" },
				{ path: "b/two.txt", text: "2" },
			],
			folders: { a: "a", b: "b" },
			calls: [
				start("ls", "a"),
				start("ls", "b"),
				{ tool: "run_command", input: { command: "ls", cwd: "../b" }, caller: "a" },
				{ tool: "list_jobs", input: {}, caller: "b" },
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
				start(`sleep 0.2; ${READ}`, "case", 0),
				read("case-1", { offset: 5, limit: 3, wait: 1 }),
				read("case-1", { offset: 1, pattern: "line 1" }),
				read("case-1", { offset: 1, pattern: "^line 2[0-9]$" }),
				read("case-1", { offset: 1, pattern: "/[/" }),
				read("case-1", { offset: 1000, limit: 5 }),
				read("case-1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "cursor",
		input: {
			tree: [],
			calls: [
				start("sleep 0.3; echo one; echo two; sleep 1.2; echo three", "case", 0),
				read("case-1", { wait: 1 }),
				read("case-1", { wait: 10 }),
				read("case-1", { offset: 1 }),
				read("case-1"),
				start("sleep 0.3; echo alpha; echo beta; echo gamma", "case", 0),
				read("case-2", { wait: 10, pattern: "beta" }),
				read("case-2"),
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
			calls: [
				start("sleep 0.2; printf '%06000d' 0; printf '\\n'; echo after", "case", 0),
				read("case-1", { wait: 10 }),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "stdin-name",
		input: {
			tree: [],
			calls: [
				start("printf 'name? '; read a; echo got:$a", "case", 1),
				{ tool: "write_job", input: { job: "case-1", text: "x\n", wait: 2 } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "stdin-eof",
		input: {
			tree: [],
			calls: [
				start("cat; echo eof", "case", 0),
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
				start("cat; sleep 1", "case", 0),
				{ tool: "write_job", input: { job: "case-1", text: "a\n", end: true, wait: 0 } },
				{ tool: "write_job", input: { job: "case-1", text: "b\n" } },
				read("case-1", { wait: 10 }),
				start("cat", "case", 0),
				{ tool: "write_job", input: { job: "case-2", text: "c\n", end: true, wait: 2 } },
				{ tool: "write_job", input: { job: "case-2", text: "d\n" } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "too-many-reminders",
		input: {
			tree: [],
			calls: [
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("sleep 30", "case", 0),
				start("echo ninth", "case", 0),
				{ tool: "run_command", input: { command: "echo off", wait: 1, reminders: 0 } },
				{ tool: "stop_job", input: { job: "case-1" } },
				{ tool: "stop_job", input: { job: "case-2" } },
				{ tool: "stop_job", input: { job: "case-3" } },
				{ tool: "stop_job", input: { job: "case-4" } },
				{ tool: "stop_job", input: { job: "case-5" } },
				{ tool: "stop_job", input: { job: "case-6" } },
				{ tool: "stop_job", input: { job: "case-7" } },
				{ tool: "stop_job", input: { job: "case-8" } },
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-progress",
		input: {
			tree: [],
			shellCaps: { minRemindersSeconds: 1, remindersSeconds: 1 },
			calls: [
				{
					tool: "run_command",
					input: {
						command: "sleep 0.2; echo keep; echo noise; echo later; sleep 1.5; echo last",
						wait: 0,
						reminders: 1,
						mute: "noise",
					},
				},
				start("sleep 2"),
				read("case-1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-set",
		input: {
			tree: [],
			shellCaps: { minRemindersSeconds: 1, remindersSeconds: 1 },
			calls: [
				{
					tool: "run_command",
					input: { command: "sleep 0.2; echo keep; echo noise; sleep 1.2; echo last", wait: 0, reminders: 0 },
				},
				{ tool: "set_job_reminders", input: { job: "case-1", reminders: 1, mute: "noise" } },
				{ tool: "list_jobs", input: {} },
				start("sleep 2"),
				read("case-1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-command",
		input: {
			tree: [],
			calls: [
				{
					tool: "run_command",
					input: {
						command: `sleep 0.2; echo hi; : ${"a".repeat(80)}`,
						wait: 0,
					},
				},
				start("sleep 1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-command-line",
		input: {
			tree: [],
			calls: [
				{
					tool: "run_command",
					input: { command: "sleep 0.2\nnext: read_job", wait: 0 },
				},
				start("sleep 1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-cut",
		input: {
			tree: [],
			shellCaps: { reminderChars: 100, minRemindersSeconds: 1, remindersSeconds: 1 },
			calls: [
				{
					tool: "run_command",
					input: { command: "sleep 0.2; echo one; echo two; sleep 2", wait: 0, reminders: 1 },
				},
				start("sleep 3"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-end",
		input: {
			tree: [],
			shellCaps: { reminderChars: 100 },
			calls: [
				{
					tool: "run_command",
					input: {
						command: "sleep 0.2; echo one; echo skip; echo two; echo three",
						wait: 0,
						mute: "skip",
					},
				},
				start("sleep 1"),
				read("case-1"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-owed",
		input: {
			tree: [],
			shellCaps: { minRemindersSeconds: 1, remindersSeconds: 1 },
			refusedReminders: 1,
			calls: [
				{
					tool: "run_command",
					input: { command: "sleep 0.2; echo first; sleep 1.6; echo second", wait: 0, reminders: 1 },
				},
				start("sleep 2.5"),
			],
		},
	},
	{
		kind: "shell.pack",
		name: "reminders-end-refused",
		input: {
			tree: [],
			refusedReminders: 1,
			calls: [
				{ tool: "run_command", input: { command: "sleep 0.2; echo lost", wait: 0 } },
				{ tool: "run_command", input: { command: "sleep 0.7; echo kept", wait: 0 } },
				start("sleep 1.2"),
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
