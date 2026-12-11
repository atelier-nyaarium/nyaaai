// Sources cases: pasted strings, source files and the lock.

import type { CaseSource } from "../caseAdapter";
import { skillCases } from "./skills";
import { heldCases } from "./sourcesHeld";
import { storeCases } from "./sourcesStore";

////////////////////////////////
//  Constants

const parse = (name: string, text: string): CaseSource => ({ kind: "sources.parse", name, input: { text } });

const matter = (name: string, text: string): CaseSource => ({ kind: "sources.frontMatter", name, input: { text } });

const HASH_A = "a".repeat(64);

const HASH_B = "b".repeat(64);

const SHA = "0123456789abcdef0123456789abcdef01234567";

const MARKET = {
	id: "m1",
	what: "marketplace",
	name: "tools",
	place: { kind: "github", owner: "acme", repo: "market" },
};

const PLUGIN = {
	id: "p1",
	what: "plugin",
	name: "linter",
	place: { kind: "github", owner: "other", repo: "linter" },
	from: "m1",
};

const LOCAL = { id: "s1", what: "skill", name: "notes", place: { kind: "local", path: "/home/me/skills/notes" } };

const MARKET_FILE = JSON.stringify({
	name: "tools",
	owner: { name: "Acme" },
	description: "Acme's plugins.",
	metadata: { pluginRoot: "plugins" },
	extra: 1,
	plugins: [
		{ name: "inside", source: "./inside", description: "Kept in this repository." },
		{ name: "repo", source: { source: "github", repo: "other/linter" } },
		{ name: "pinned", source: { source: "github", repo: "other/linter", ref: "v2", sha: SHA } },
		{ name: "tagged", source: { source: "github", repo: "other/linter", ref: "v2" } },
		{ name: "url", source: { source: "url", url: "https://github.com/other/tool.git" } },
		{
			name: "subdir",
			source: { source: "git-subdir", url: "git@github.com:other/mono.git", path: "packages/tool", ref: "main" },
		},
		{ name: "elsewhere", source: { source: "url", url: "https://gitlab.example/other/tool.git" } },
		{ name: "package", source: { source: "npm", package: "tool" } },
		{ name: "runs", source: { source: "command", command: "make" } },
		{ name: "climbs", source: "../../up" },
		{ name: "bare" },
		{ name: "half", source: { source: "github", repo: "other" } },
	],
});

////////////////////////////////
//  Cases

export const sourcesCases: CaseSource[] = [
	parse("empty", "  "),
	parse("short", "acme/market"),
	parse("short-ref", "acme/market@v2"),
	parse("short-hash-ref", "acme/market#main"),
	parse("short-sha", `acme/market@${SHA}`),
	parse("short-no-ref", "acme/market@"),
	parse("short-three-parts", "acme/market/extra"),
	parse("short-bad-name", "ac me/market"),
	parse("short-dots", "acme/.."),
	parse("listed", "linter@tools"),
	parse("listed-bad", "lin!ter@tools"),
	parse("https", "https://github.com/Acme/Market"),
	parse("https-bare", "github.com/acme/market"),
	parse("https-git", "https://github.com/acme/market.git"),
	parse("https-www-query", "https://www.github.com/acme/market?tab=readme#top"),
	parse("https-tree", "https://github.com/acme/market/tree/main/plugins/linter"),
	parse("https-tree-root", "https://github.com/acme/market/tree/v2"),
	parse("https-blob-skill", "https://github.com/acme/market/blob/main/skills/notes/SKILL.md"),
	parse("https-blob-manifest", "https://github.com/acme/market/blob/main/.claude-plugin/marketplace.json"),
	parse("https-issues", "https://github.com/acme/market/issues/4"),
	parse("https-owner-only", "https://github.com/acme"),
	parse("https-climbs", "https://github.com/acme/market/tree/main/../../x"),
	parse("raw", `https://raw.githubusercontent.com/acme/market/${SHA}/.claude-plugin/marketplace.json`),
	parse("raw-short", "https://raw.githubusercontent.com/acme/market"),
	parse("other-host", "https://gitlab.example/acme/market"),
	parse("ssh-url", "  ssh://git@GitHub.com/acme/market.git\n"),
	parse("other-scheme", "ftp://github.com/acme/market"),
	parse("remote", "git@github.com:acme/market.git"),
	parse("remote-other", "git@gitlab.example:acme/market.git"),
	parse("remote-deep", "git@github.com:acme/market/extra.git"),
	parse("local-absolute", "/home/me/skills/notes"),
	parse("local-home", "~/skills/notes"),
	parse("local-relative", "./skills/my notes"),
	parse("local-drive", "C:\\Users\\me\\skills"),
	parse("local-share", "\\\\host\\share\\skills"),
	parse("words", "not a source"),

	matter("none", "# Notes\n\nNo header here.\n"),
	matter(
		"plain",
		"---\nname: notes\ndescription: Keeps notes in order. Use it when a note is asked for.\n---\n\n# Notes\n",
	),
	matter("crlf-bom", "\uFEFF---\r\nname: notes\r\n---\r\nBody\r\nline\r\n"),
	matter("quoted", "---\nname: \"no\\tes: \\\"a\\\"\"\ndescription: 'it''s # kept'   # dropped\n---\n"),
	matter("comments", "---\n# about\nname: notes # trailing\n\ndescription: a#b\n---\n"),
	matter("wrapped", "---\ndescription: Keeps notes\n  in order,\n\n  every day.\nname: notes\n---\n"),
	matter("literal", "---\ndescription: |\n  First line.\n    Deeper.\n\n  Last line.\n\nname: notes\n---\n"),
	matter("folded", "---\ndescription: >-\n  Keeps notes\n  in order.\n\n  Every day.\nname: notes\n---\n"),
	matter(
		"lists",
		'---\nallowed-tools:\n  - Read\n  - "Bash(git log:*)"\n  # none else\ntags: [a, \'b, c\', "d"]\nempty: []\n---\n',
	),
	matter(
		"map-skipped",
		"---\nname: notes\nmetadata:\n  author: me\n  deep:\n    more: 1\nhooks: {a: 1}\ndescription: Kept.\n---\n",
	),
	matter("empty-value", "---\nname:\ndescription: Kept.\n---\n"),
	matter("twice", "---\nname: first\nname: second\n---\n"),
	matter("colon-in-value", "---\ndescription: Use when: always. See http://example.test/a\n---\n"),
	matter("empty-header", "---\n---\nBody\n"),
	matter("unclosed", "---\nname: notes\n"),
	matter("no-colon", "---\nname notes\n---\n"),
	matter("indented-key", "---\n  name: notes\n---\n"),
	matter("open-quote", '---\nname: "notes\n---\n'),
	matter("bad-escape", '---\nname: "no\\xtes"\n---\n'),
	matter("after-quote", '---\nname: "notes" more\n---\n'),
	matter("open-flow", "---\ntags: [a, b\n---\n"),
	matter("nested-flow", "---\ntags: [a, [b]]\n---\n"),
	matter("bad-block-style", "---\ndescription: |2\n  text\n---\n"),
	matter("list-of-maps", "---\nitems:\n  - name: a\n    value: 1\n---\n"),
	matter("late-fence", "text\n---\nname: notes\n---\n"),

	{
		kind: "sources.marketplace",
		name: "on-github",
		input: { text: MARKET_FILE, at: { kind: "github", owner: "acme", repo: "market", sha: SHA } },
	},
	{
		kind: "sources.marketplace",
		name: "on-disk",
		input: { text: MARKET_FILE, at: { kind: "local", path: "/home/me/market/" } },
	},
	{
		kind: "sources.marketplace",
		name: "owner-as-text",
		input: {
			text: JSON.stringify({ name: "tools", owner: "Acme", plugins: [] }),
			at: { kind: "local", path: "/m" },
		},
	},
	{
		kind: "sources.marketplace",
		name: "no-plugins",
		input: { text: JSON.stringify({ name: "tools" }), at: { kind: "local", path: "/m" } },
	},
	{
		kind: "sources.marketplace",
		name: "unnamed-plugin",
		input: {
			text: JSON.stringify({ name: "tools", plugins: [{ source: "./a" }] }),
			at: { kind: "local", path: "/m" },
		},
	},
	{ kind: "sources.marketplace", name: "not-json", input: { text: "{", at: { kind: "local", path: "/m" } } },
	{
		kind: "sources.marketplace",
		name: "plugins-made-of-skills",
		input: {
			text: JSON.stringify({
				name: "tools",
				plugins: [
					{ name: "two", source: "./", skills: ["./skills/pdf", "skills/docx/", "./skills/pdf"] },
					{ name: "none", source: "./", skills: [] },
					{ name: "all", source: "./", skills: null },
					{ name: "elsewhere", source: "./", skills: ["./extras/pdf"] },
					{ name: "deeper", source: "./", skills: ["./skills/pdf/inner"] },
					{ name: "the-folder-itself", source: "./", skills: ["./skills"] },
					{ name: "leaving", source: "./", skills: ["../skills/pdf"] },
					{ name: "not-a-list", source: "./", skills: "./skills/pdf" },
					{ name: "not-text", source: "./", skills: [7] },
					{ name: "no-place", source: { source: "npm", package: "x" }, skills: ["./skills/pdf"] },
				],
			}),
			at: { kind: "github", owner: "acme", repo: "market" },
		},
	},

	{
		kind: "sources.plugin",
		name: "whole",
		input: {
			text: JSON.stringify({
				name: "linter",
				version: "1.2.3",
				description: "Lints.",
				author: { name: "Other", email: "o@example.test" },
				keywords: ["lint"],
			}),
		},
	},
	{
		kind: "sources.plugin",
		name: "author-as-text",
		input: { text: JSON.stringify({ name: "linter", author: "Other" }) },
	},
	{ kind: "sources.plugin", name: "unnamed", input: { text: JSON.stringify({ version: "1" }) } },
	{ kind: "sources.plugin", name: "a-list", input: { text: "[]" } },

	{
		kind: "sources.skill",
		name: "whole",
		input: {
			text: "---\nname: notes\ndescription: Keeps notes.\nmodel: small\n---\n\n# Notes\n\nWrite them down.\n",
		},
	},
	{ kind: "sources.skill", name: "no-header", input: { text: "# Notes\n" } },
	{ kind: "sources.skill", name: "list-for-a-name", input: { text: "---\nname: [a]\ndescription: Kept.\n---\n" } },
	{ kind: "sources.skill", name: "unreadable", input: { text: '---\nname: "notes\n---\n' } },
	{
		kind: "sources.skill",
		name: "modes-on-a-line-and-a-notice-block",
		input: {
			text: "---\nname: style\nagent-mode: coding, explore\nsticky-notice: |\n  Run the gate.\n\n   \n  Ask   before a push.\n---\n\nBody.\n",
		},
	},
	{
		kind: "sources.skill",
		name: "modes-as-a-flow-list-and-a-notice-list",
		input: {
			text: '---\nagent-mode: [coding, "explore"]\nsticky-notice:\n  - Run the gate.\n  - ""\n  - Ask before a push.\n---\n',
		},
	},
	{
		kind: "sources.skill",
		name: "modes-as-a-block-list",
		input: { text: "---\nagent-mode:\n  - coding\n  - explore\n---\n" },
	},
	{
		kind: "sources.skill",
		name: "a-repeated-mode-and-names-that-are-not-one",
		input: { text: "---\nagent-mode: explore, code review, v1.2, coding, explore, , m\u{f6}de, a_b-9\n---\n" },
	},
	{
		kind: "sources.skill",
		name: "no-mode-that-is-a-name-and-a-blank-notice",
		input: { text: '---\nname: style\nagent-mode: [code review, v1.2]\nsticky-notice: "  "\n---\n' },
	},

	{
		kind: "sources.kind",
		name: "marketplace",
		input: { files: ["README.md", ".claude-plugin/marketplace.json", ".claude-plugin/plugin.json"] },
	},
	{
		kind: "sources.kind",
		name: "plugin-by-file",
		input: { files: [".claude-plugin/plugin.json", "skills/b/SKILL.md", "skills/a/SKILL.md", "skills/a/extra.md"] },
	},
	{
		kind: "sources.kind",
		name: "plugin-by-skills",
		input: { files: ["skills/a/SKILL.md", "skills/SKILL.md", "skills/a/deep/SKILL.md", "other/b/SKILL.md"] },
	},
	{ kind: "sources.kind", name: "skill", input: { files: ["SKILL.md", "notes.md"] } },
	{ kind: "sources.kind", name: "nothing", input: { files: ["README.md", "skill.md"] } },

	{
		kind: "sources.lock",
		name: "add-approve-update",
		input: {
			steps: [
				{ op: "add", source: MARKET },
				{ op: "add", source: PLUGIN },
				{ op: "fetch", id: "p1", content: { hash: HASH_A, sha: SHA, fetchedMs: 1000 } },
				{ op: "policy", id: "p1" },
				{ op: "approve", id: "p1", hash: HASH_A },
				{ op: "fetch", id: "p1", content: { hash: HASH_B, fetchedMs: 2000 } },
				{ op: "rollBack", id: "p1", hash: HASH_B },
				{ op: "approve", id: "p1", hash: HASH_B },
				{ op: "rollBack", id: "p1", hash: HASH_A },
				{ op: "fetch", id: "p1", content: { hash: HASH_A, fetchedMs: 3000 } },
			],
		},
	},
	{
		kind: "sources.lock",
		name: "refusals",
		input: {
			steps: [
				{ op: "add", source: PLUGIN },
				{ op: "add", source: MARKET },
				{ op: "add", source: MARKET },
				{
					op: "add",
					source: { ...MARKET, id: "m2", place: { kind: "github", owner: "ACME", repo: "Market" } },
				},
				{ op: "add", source: { ...PLUGIN, from: "nope" } },
				{ op: "fetch", id: "nope", content: { hash: HASH_A, fetchedMs: 1 } },
				{ op: "approve", id: "m1", hash: HASH_A },
				{ op: "rollBack", id: "m1", hash: HASH_A },
				{ op: "autoUpdate", id: "nope", on: true },
				{ op: "policy", id: "nope" },
				{ op: "trust", author: { kind: "marketplace", id: "nope" }, on: true },
			],
		},
	},
	{
		kind: "sources.lock",
		name: "parts-of-one-place",
		input: {
			steps: [
				{ op: "add", source: MARKET },
				{ op: "add", source: { ...PLUGIN, skills: ["pdf", "docx"] } },
				{ op: "add", source: { ...PLUGIN, id: "p2", skills: ["docx", "pdf"] } },
				{ op: "add", source: { ...PLUGIN, id: "p3", skills: ["pdf"] } },
				{ op: "add", source: { ...PLUGIN, id: "p4", skills: [] } },
				{ op: "add", source: { ...PLUGIN, id: "p5" } },
				{ op: "add", source: { ...PLUGIN, id: "p6" } },
				{ op: "add", source: { ...PLUGIN, id: "p7", skills: ["pdf", "pdf"] } },
			],
		},
	},
	{
		kind: "sources.lock",
		name: "trust-and-auto-update",
		input: {
			steps: [
				{ op: "add", source: MARKET },
				{ op: "add", source: PLUGIN },
				{ op: "add", source: LOCAL },
				{ op: "policy", id: "p1" },
				{ op: "policy", id: "s1" },
				{ op: "autoUpdate", id: "s1", on: true },
				{ op: "autoUpdate", id: "p1", on: true },
				{ op: "policy", id: "p1" },
				{ op: "autoUpdate", id: "p1", on: false },
				{ op: "trust", author: { kind: "marketplace", id: "m1" }, on: true },
				{ op: "policy", id: "p1" },
				{ op: "policy", id: "m1" },
				{ op: "trust", author: { kind: "marketplace", id: "m1" }, on: false },
				{ op: "trust", author: { kind: "owner", owner: "Other" }, on: true },
				{ op: "trust", author: { kind: "owner", owner: "other" }, on: true },
				{ op: "policy", id: "p1" },
				{ op: "policy", id: "m1" },
			],
		},
	},
	{
		kind: "sources.lock",
		name: "remove-a-marketplace",
		input: {
			steps: [
				{ op: "add", source: MARKET },
				{ op: "add", source: PLUGIN },
				{ op: "add", source: LOCAL },
				{ op: "trust", author: { kind: "marketplace", id: "m1" }, on: true },
				{ op: "trust", author: { kind: "owner", owner: "other" }, on: true },
				{ op: "remove", id: "m1" },
				{ op: "remove", id: "nope" },
			],
		},
	},
	...storeCases,
	...heldCases,
	...skillCases,
];
