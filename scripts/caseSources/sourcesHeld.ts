// Cases of the calls a host makes on its sources, and of the lock as text. Every repository and folder is made up.

import type { CaseSource } from "../caseAdapter";
import { blob, COMMIT, file, GONE, raw, tree } from "./sourcesStore";

////////////////////////////////
//  Constants

const NOTES = "---\nname: notes\ndescription: Keeps notes.\n---\n# Notes\n\nKeep them short.\n";

const NEWER = `${NOTES}\nDate each one.\n`;

const NAMELESS = "# A skill\n\nIt has no header.\n";

const MANIFEST = JSON.stringify({ name: "linter", version: "1.2.0" });

const MARKET = JSON.stringify({
	name: "tools",
	owner: { name: "Acme" },
	plugins: [
		{ name: "linter", source: "./plugins/linter" },
		{ name: "docs", source: "./", skills: ["./skills/pdf", "./skills/docx"] },
		{ name: "one", source: "./", skills: ["./skills/pdf"] },
		{ name: "far", source: { source: "npm", package: "far" } },
	],
});

/** A skill's folder. */
const NOTES_AT = { path: "/work/notes", tree: [file("SKILL.md", NOTES), file("more.md", "More.\n")] };

/** A marketplace's folder, with skills two of its plugins are made of. */
const MARKET_AT = {
	path: "/work/market",
	tree: [
		file(".claude-plugin/marketplace.json", MARKET),
		file("skills/pdf/SKILL.md", NOTES),
		file("skills/docx/SKILL.md", NOTES),
		file("skills/docx/form.md", "A form.\n"),
		file("skills/other/SKILL.md", NOTES),
		file("README.md", "Tools.\n"),
	],
};

const LINTER_AT = {
	path: "/work/market/plugins/linter",
	tree: [file(".claude-plugin/plugin.json", MANIFEST), file("skills/lint/SKILL.md", NOTES)],
};

const ACME = { kind: "owner", owner: "acme" };

/** One skill of a repository, first fetched: its commit, no marketplace file, its tree, its file. */
const first = (text: string) => [COMMIT, GONE, tree([blob("SKILL.md")]), raw(text)];

/** The same repository fetched again as the skill it is. */
const again = (text: string) => [COMMIT, tree([blob("SKILL.md")]), raw(text)];

////////////////////////////////
//  Functions & Helpers

const held = (name: string, input: object): CaseSource => ({ kind: "sources.held", name, input });

const add = (text: string, as?: string) => ({ do: "add", text, ...(as === undefined ? {} : { as }) });

const lockOf = (name: string, lock: object | string): CaseSource => ({
	kind: "sources.lockOf",
	name,
	input: { text: typeof lock === "string" ? lock : JSON.stringify(lock) },
});

const source = (id: string, more: object = {}) => ({
	id,
	what: "skill",
	name: id,
	place: { kind: "github", owner: "acme", repo: id },
	held: [],
	...more,
});

const lock = (sources: object[], trusted: object[] = []) => ({ version: 1, sources, trusted });

////////////////////////////////
//  Cases

export const heldCases: CaseSource[] = [
	held("a-local-skill-is-in-use-at-once", {
		folders: [NOTES_AT],
		calls: [add("/work/notes"), { do: "review", id: "s1" }, { do: "list" }],
	}),
	held("the-same-place-twice", { folders: [NOTES_AT], calls: [add("/work/notes"), add("/work/notes")] }),
	held("a-paste-that-names-nothing", {
		calls: [add(""), add("https://example.com/acme/tools"), add("../up"), { do: "list" }],
	}),
	held("a-folder-that-is-no-source", {
		folders: [{ path: "/work/plain", tree: [file("README.md", "Plain.\n")] }],
		calls: [add("/work/plain"), add("/work/none")],
	}),
	held("a-kind-it-is-not", { folders: [NOTES_AT], calls: [add("/work/notes", "plugin"), { do: "list" }] }),
	held("a-plugin-named-by-its-folder", {
		folders: [{ path: "/work/kit", tree: [file("skills/a/SKILL.md", NOTES)] }],
		calls: [add("/work/kit")],
	}),
	held("a-skill-named-by-its-repository", { net: first(NAMELESS), calls: [add("acme/tools")] }),
	held("a-github-skill-waits-for-approval", {
		net: first(NOTES),
		calls: [add("acme/tools"), { do: "review", id: "s1" }, { do: "approve", id: "s1" }, { do: "list" }],
	}),
	held("an-update-with-nothing-new", {
		net: [...first(NOTES), ...again(NOTES)],
		calls: [add("acme/tools"), { do: "approve", id: "s1" }, { do: "update", id: "s1" }],
	}),
	held("an-update-waits-and-a-hash-rolled-away-from-waits-again", {
		net: [...first(NOTES), ...again(NEWER), ...again(NEWER)],
		calls: [
			add("acme/tools"),
			{ do: "approve", id: "s1" },
			{ do: "update", id: "s1" },
			{ do: "review", id: "s1" },
			{ do: "approve", id: "s1" },
			{ do: "rollBack", id: "s1", at: 0 },
			{ do: "update", id: "s1" },
		],
	}),
	held("a-trusted-owner", {
		net: [...first(NOTES), ...again(NEWER)],
		calls: [
			{ do: "trust", author: ACME, on: true },
			add("acme/tools"),
			{ do: "update", id: "s1" },
			{ do: "trust", author: ACME, on: false },
		],
	}),
	held("auto-update", {
		folders: [NOTES_AT],
		net: [...first(NOTES), ...again(NEWER)],
		calls: [
			add("acme/tools"),
			{ do: "approve", id: "s1" },
			{ do: "autoUpdate", id: "s1", on: true },
			{ do: "update", id: "s1" },
			{ do: "autoUpdate", id: "s1", on: false },
			add("/work/notes"),
			{ do: "autoUpdate", id: "s2", on: true },
		],
	}),
	held("a-local-folder-that-changed", {
		folders: [NOTES_AT],
		calls: [
			add("/work/notes"),
			{ do: "plant", path: "/work/notes", tree: [file("SKILL.md", NEWER)] },
			{ do: "update", id: "s1" },
			{ do: "rollBack", id: "s1", at: 0 },
			{ do: "update", id: "s1" },
		],
	}),
	held("a-marketplace-and-the-plugins-it-lists", {
		folders: [MARKET_AT, LINTER_AT],
		calls: [
			add("/work/market"),
			add("linter@tools"),
			add("docs@tools"),
			add("one@tools"),
			add("docs@tools"),
			add("far@tools"),
			add("nope@tools"),
			add("linter@other"),
			{ do: "review", id: "s3" },
		],
	}),
	held("a-marketplace-not-yet-in-use", {
		net: [
			COMMIT,
			raw(MARKET),
			COMMIT,
			tree([
				blob("README.md"),
				blob("plugins/linter/.claude-plugin/plugin.json"),
				blob("plugins/linter/skills/lint/SKILL.md"),
			]),
			raw(MANIFEST),
			raw(NOTES),
		],
		calls: [
			add("acme/tools"),
			add("linter@tools"),
			{ do: "approve", id: "s1" },
			add("linter@tools"),
			{ do: "trust", author: { kind: "marketplace", id: "s1" }, on: true },
		],
	}),
	held("removing-a-marketplace", {
		folders: [MARKET_AT, LINTER_AT, NOTES_AT],
		calls: [
			add("/work/market"),
			add("linter@tools"),
			add("/work/notes"),
			{ do: "trust", author: { kind: "marketplace", id: "s1" }, on: true },
			{ do: "remove", id: "s1" },
			{ do: "remove", id: "s1" },
		],
	}),
	held("what-is-not-there", {
		net: first(NOTES),
		calls: [
			{ do: "review", id: "nope" },
			{ do: "update", id: "nope" },
			{ do: "trust", author: { kind: "marketplace", id: "nope" }, on: true },
			add("acme/tools"),
			{ do: "approve", id: "s1", at: 5 },
			{ do: "rollBack", id: "s1", at: 0 },
		],
	}),
	held("a-fetch-that-fails-leaves-nothing", {
		net: [COMMIT, GONE, tree([blob("SKILL.md"), blob("more.md")]), raw(NOTES), { status: 500, text: "down" }],
		calls: [add("acme/tools"), { do: "list" }],
	}),
	held("a-lock-that-does-not-read", {
		folders: [NOTES_AT],
		lock: "{",
		calls: [{ do: "list" }, add("/work/notes"), { do: "review", id: "s1" }, { do: "remove", id: "s1" }],
	}),
	held("a-lock-held-before", {
		folders: [NOTES_AT],
		lock: JSON.stringify(lock([source("old")], [ACME])),
		calls: [{ do: "list" }, add("/work/notes")],
	}),
	lockOf("not-json", "{"),
	lockOf("not-an-object", "[]"),
	lockOf("another-version", { version: 2, sources: [], trusted: [] }),
	lockOf("empty", lock([])),
	lockOf("keys-in-another-order", '{"trusted":[],"sources":[],"version":1}'),
	lockOf(
		"all-it-may-hold",
		lock(
			[
				source("market", {
					what: "marketplace",
					held: [{ hash: "h1", fetchedMs: 1, approved: true }],
					current: "h1",
				}),
				source("listed", {
					what: "plugin",
					from: "market",
					skills: ["pdf"],
					autoUpdate: true,
					held: [
						{ hash: "h2", sha: "c".repeat(40), fetchedMs: 2, approved: true },
						{ hash: "h3", fetchedMs: 3 },
					],
					current: "h2",
				}),
				source("local", { place: { kind: "local", path: "/work/notes" } }),
			],
			[{ kind: "marketplace", id: "market" }, ACME],
		),
	),
	lockOf("an-id-twice", lock([source("a"), source("a")])),
	lockOf(
		"a-hash-held-twice",
		lock([
			source("a", {
				held: [
					{ hash: "h1", fetchedMs: 1 },
					{ hash: "h1", fetchedMs: 2 },
				],
			}),
		]),
	),
	lockOf("in-use-and-not-approved", lock([source("a", { held: [{ hash: "h1", fetchedMs: 1 }], current: "h1" })])),
	lockOf("in-use-and-not-held", lock([source("a", { current: "h1" })])),
	lockOf("listed-by-no-marketplace", lock([source("a"), source("b", { from: "a" })])),
	lockOf("listed-by-one-that-is-gone", lock([source("b", { from: "a" })])),
	lockOf("trust-of-no-marketplace", lock([source("a")], [{ kind: "marketplace", id: "a" }])),
];
