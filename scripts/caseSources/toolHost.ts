// Tool host cases: mounts, the pipeline, the wrapper, and the ports. Run with bun scripts/cases.ts.

import type { CaseSource } from "../caseAdapter";
import type { Json } from "./codecFixtures";

////////////////////////////////
//  Constants

const PATH_IN = {
	type: "object",
	properties: { path: { type: "string" } },
	required: ["path"],
	additionalProperties: false,
};

const FORCE_IN = {
	type: "object",
	properties: { path: { type: "string" }, force: { type: "boolean" } },
	required: ["path"],
	additionalProperties: false,
};

const DONE_OUT = {
	type: "object",
	properties: { done: { type: "boolean" } },
	required: ["done"],
	additionalProperties: false,
};

const AT_A = { path: "a" };

/** Past the case's 40-byte limit. */
const HUGE = { path: "x".repeat(60) };

////////////////////////////////
//  Functions & Helpers

const run = (name: string, input: Json): CaseSource => ({
	kind: "toolHost.run",
	name,
	input: { mounts: [], calls: [], ...input },
});

const listing = (name: string, rest: Json = {}): Json => ({
	name,
	description: `The ${name} tool.`,
	inputSchema: PATH_IN,
	...rest,
});

const tool = (name: string, answers: Json[], rest: Json = {}, traits: Json = {}): Json => ({
	listing: listing(name, traits),
	outputSchema: {},
	answers,
	...rest,
});

const mount = (tools: Json[], answered: Json[] = [], rest: Json = {}): Json => ({
	source: "case",
	tools,
	answered,
	...rest,
});

const value = (held: unknown, rest: Json = {}): Json => ({ kind: "value", value: held, ...rest });

const failure = (code: string, rest: Json = {}): Json => ({
	kind: "failure",
	error: { code, message: `It failed: ${code}.`, fix: "Try again later." },
	...rest,
});

const crash = (message: string): Json => ({ kind: "throw", message });

const wrote = (...files: string[]): Json => ({ kind: "written", files });

const seen = (file: string): Json => ({ kind: "read", file, from: 1, to: 10 });

const view = (file: string, hash: string): Json => ({ file, hash, whole: true });

const call = (name: string, input: unknown = AT_A, rest: Json = {}): Json => ({ tool: name, input, ...rest });

const refusal = (code: string): Json => ({ code, message: `Refused: ${code}.`, fix: "Ask the person." });

const READ_ONLY = { readOnly: true };

const RELOAD = listing("reload_tools", { inputSchema: { type: "object", properties: {} }, reloads: true });

////////////////////////////////
//  Cases

export const toolHostCases: CaseSource[] = [
	run("every-status-and-what-the-model-reads", {
		mounts: [
			mount([
				tool(
					"edit",
					[
						value({ done: true }),
						value({ done: true }, { note: "Checked twice." }),
						failure("busy", { effect: wrote("a") }),
						value({ done: "yes" }, { effect: wrote("b") }),
						value({ done: "yes" }, { effect: seen("c") }),
					],
					{ outputSchema: DONE_OUT },
				),
			]),
		],
		calls: [call("edit"), call("edit"), call("edit"), call("edit"), call("edit")],
	}),
	run("a-mount-lands-whole-or-not-at-all", {
		mounts: [
			mount([tool("read", [], READ_ONLY, { restores: true })]),
			mount(
				[
					tool("fine", []),
					tool("read", [], READ_ONLY),
					tool("has space", []),
					tool("loose", [], {}, { inputSchema: { type: "object", patternProperties: {} } }),
					tool("vague", [], { outputSchema: { type: "object", if: {} } }),
					tool("again", [], {}, { pinned: true }),
					tool("finder", [], {}, { searches: true }),
				],
				[listing("orphan"), listing("both", { searches: true, reloads: true })],
			),
			mount([tool("write", [])], [], { readOnly: true }),
		],
		calls: [call("fine")],
	}),
	run("pipeline-refusals-come-in-order", {
		maxInputBytes: 40,
		mounts: [
			mount([
				tool("edit", [value("edited")], {
					listing: listing("edit", { inputSchema: FORCE_IN }),
					rules: [{ message: "Force is never allowed.", key: "force" }],
				}),
			]),
		],
		calls: [
			call("nope", AT_A, { ports: { resolve: { kind: "refuse", error: refusal("notYours") } } }),
			call("nope"),
			call("edit", HUGE, { shown: listing("edit", { inputSchema: FORCE_IN, description: "Old." }) }),
			call("edit", HUGE, { ports: { admit: { kind: "refuse", error: refusal("busy") } } }),
			call("edit", { ...HUGE, force: 1 }),
			call("edit", { path: 5, force: true }),
			call("edit", { path: "a", force: true }),
			call("edit", { path: "a" }, { shown: listing("edit", { inputSchema: FORCE_IN }) }),
		],
	}),
	run("a-wrapper-rewrites-fans-out-throws-and-keeps-next", {
		mounts: [
			mount([
				tool("write", [
					value("moved"),
					value("one", { effect: { ...wrote("a"), views: [view("a", "a1")] } }),
					value("two", { effect: { ...wrote("a", "b"), views: [view("a", "a2"), view("b", "b1")] } }),
					value("three", { effect: wrote("c") }),
				]),
			]),
		],
		calls: [
			call("write", AT_A, { ports: { around: { kind: "next", times: 1, input: { path: "elsewhere" } } } }),
			call("write", AT_A, { ports: { around: { kind: "next", times: 1, input: { path: 7 } } } }),
			call("write", AT_A, { ports: { around: { kind: "next", times: 2 } } }),
			call("write", AT_A, { ports: { around: { kind: "throw", message: "The wrapper broke.", next: true } } }),
			call("write", AT_A, { ports: { around: { kind: "keep", outcome: { status: "ok", value: "kept" } } } }),
		],
	}),
	run("a-landed-write-outlives-what-comes-after-it", {
		mounts: [
			mount([
				tool("write", [
					value("one", { effect: wrote("a") }),
					value("two", { effect: wrote("b") }),
					value("three", { effect: wrote("c") }),
					value("four"),
					value("five", { effect: wrote("e") }),
					value("six", { effect: wrote("f") }),
				]),
			]),
		],
		calls: [
			call("write", AT_A, {
				ports: { around: { kind: "replace", outcome: { status: "refused", error: refusal("undone") } } },
			}),
			call("write", AT_A, {
				ports: { settled: { kind: "answer", outcome: { status: "refused", error: refusal("late") } } },
			}),
			call("write", AT_A, { ports: { settled: { kind: "throw", message: "The ledger broke." } } }),
			call("write", AT_A, { ports: { settled: { kind: "note", note: "Saved to the ledger." } } }),
			call("write", AT_A, { ports: { around: { kind: "wipe" } } }),
			call("write", AT_A, { ports: { settled: { kind: "wipe" } } }),
		],
	}),
	run("only-the-tool-the-caller-was-shown-runs", {
		mounts: [
			mount(
				[tool("read", [value("one"), value("two")], READ_ONLY, { restores: true }), tool("edit", [])],
				[RELOAD],
			),
		],
		calls: [
			call("read", AT_A, { shown: listing("read") }),
			call("read", AT_A, { shown: listing("read", { description: "Reads, as it once did." }) }),
			call("read", AT_A, { restores: true, room: 500 }),
			call("edit", AT_A, { restores: true }),
		],
	}),
	run("a-tool-unmounted-while-its-call-resolves-is-removed-for-a-caller-shown-it", {
		mounts: [mount([tool("read", [], READ_ONLY)]), mount([], [RELOAD])],
		calls: [
			call("read", AT_A, { shown: listing("read"), ports: { resolve: { kind: "bind", unmount: 0 } } }),
			call("read"),
		],
	}),
	run("ports-that-throw-a-cancel-and-a-crash-each-end-once", {
		mounts: [mount([tool("edit", [crash("The disk is gone.")])])],
		calls: [
			call("edit", AT_A, { ports: { resolve: { kind: "throw", message: "No session." } } }),
			call("edit", AT_A, { ports: { admit: { kind: "throw", message: "No policy." } } }),
			call("edit", AT_A, { ports: { around: { kind: "throw", message: "No wrapper.", next: false } } }),
			call("edit", AT_A, { ports: { resolve: { kind: "bind", cancelled: true } } }),
			call("edit"),
		],
	}),
];
