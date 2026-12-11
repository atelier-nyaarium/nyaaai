// Cases of held content: the store, a fetch, a review and an update. Every repository is made up.

import { treeHash } from "@nyaaai/agentic/sources/store";
import { sha256Hex } from "@nyaaai/contract/sha256";
import { utf8Bytes } from "@nyaaai/contract/text";
import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Constants

export const SHA = "0123456789abcdef0123456789abcdef01234567";

const API = "https://api.github.com/repos/acme/tools";

const SKILL = "---\nname: notes\ndescription: Keeps notes.\n---\n# Notes\n\nKeep them short.\n";

const MANIFEST = JSON.stringify({ name: "linter", version: "1.2.0", description: "Lints." });

const MARKET = JSON.stringify({
	name: "tools",
	owner: { name: "Acme" },
	plugins: [{ name: "linter", source: "./plugins/linter" }],
});

const GITHUB = { kind: "github", owner: "acme", repo: "tools" };

const LOCAL = { kind: "local", path: "/home/me/skills/notes" };

/** A commit's hash, as the API answers it alone. */
export const COMMIT = { status: 200, text: `${SHA}\n` };

export const GONE = { status: 404, text: "Not Found" };

/** What one `SKILL.md` holding `x` is held under. */
const HASH_OF_X = treeHash(new Map([["SKILL.md", sha256Hex(utf8Bytes("x"))]]));

////////////////////////////////
//  Functions & Helpers

export const file = (path: string, text: string) => ({ path, text });

export const blob = (path: string, mode = "100644") => ({ path, mode, type: "blob", sha: "b".repeat(40) });

const folder = (path: string, sha = "c".repeat(40)) => ({ path, mode: "040000", type: "tree", sha });

export const tree = (entries: object[], truncated = false) => ({
	status: 200,
	text: JSON.stringify({ tree: entries, truncated }),
});

export const raw = (text: string) => ({ status: 200, text });

const hold = (name: string, input: object): CaseSource => ({ kind: "sources.hold", name, input });

const fetch = (name: string, input: object): CaseSource => ({ kind: "sources.fetch", name, input });

const review = (name: string, input: object): CaseSource => ({
	kind: "sources.review",
	name,
	input: { at: GITHUB, name: "fallback", ...input },
});

const held = (id: string, what: string, place: object, more: object = {}) => ({
	id,
	what,
	name: id,
	place,
	held: [],
	...more,
});

const lockOf = (...sources: object[]) => ({ version: 1, sources, trusted: [] });

const update = (name: string, input: object): CaseSource => ({
	kind: "sources.update",
	name,
	input: { nowMs: 5000, ...input },
});

////////////////////////////////
//  Cases

const storeOnly: CaseSource[] = [
	{
		kind: "sources.heldPath",
		name: "paths",
		input: {
			paths: [
				"a.md",
				"a/b.md",
				"a b/c d.md",
				"\u{e9}/\u{1F600}.md",
				".github/x.yml",
				"a/.gitignore",
				"",
				"/abs",
				"../up",
				"a/../b",
				"a//b",
				"a/./b",
				"a/",
				".",
				"a\\b",
				"a\tb",
				".git/config",
				"x/.git/config",
				"node_modules/y.js",
				"x/node_modules/y.js",
				"node_modules",
			],
		},
	},
	{
		kind: "sources.treeHash",
		name: "sorted-by-path",
		input: {
			files: [
				{ path: "b.md", hash: "2".repeat(64) },
				{ path: "a/\u{1F600}.md", hash: "1".repeat(64) },
				{ path: "a/\u{ff5e}.md", hash: "3".repeat(64) },
			],
		},
	},
	{ kind: "sources.treeHash", name: "no-files", input: { files: [] } },
	hold("files", { files: [file("SKILL.md", SKILL), file("docs/a.md", "A\n"), { path: "bin/x", base64: "AP8A" }] }),
	hold("one-empty-file", { files: [file("SKILL.md", "")] }),
	hold("no-files", { files: [] }),
	hold("path-leaves", { files: [file("SKILL.md", SKILL), file("../up.md", "x")] }),
	hold("path-left-out", { files: [file(".git/config", "x")] }),
	hold("path-twice", { files: [file("a.md", "1"), file("a.md", "2")] }),
	hold("too-many-files", {
		files: [file("a.md", "1"), file("b.md", "2")],
		caps: { files: 1, fileBytes: 9, totalBytes: 9 },
	}),
	hold("file-too-large", { files: [file("a.md", "1234")], caps: { files: 9, fileBytes: 3, totalBytes: 9 } }),
	hold("all-too-large", {
		files: [file("a.md", "123"), file("b.md", "123")],
		caps: { files: 9, fileBytes: 3, totalBytes: 5 },
	}),
	hold("at-the-caps", {
		files: [file("a.md", "123"), file("b.md", "12")],
		caps: { files: 2, fileBytes: 3, totalBytes: 5 },
	}),
	hold("ends-refused", { files: [file("a.md", "1")], ends: { ok: false, why: "unreadable", file: "b.md" } }),
	hold("temp-is-taken", { files: [file("a.md", "1")], store: [{ path: ".incoming/left.md", text: "x" }] }),
	hold("a-folder-where-a-file-goes", { files: [file("a/b.md", "1"), file("a", "2")] }),
	{
		kind: "sources.sweep",
		name: "keeps-what-is-named",
		input: {
			store: [
				{ path: "aaa/SKILL.md", text: "a" },
				{ path: "bbb/deep/x.md", text: "b" },
				{ path: ".incoming/half.md", text: "c" },
				{ path: "stray.txt", text: "d" },
			],
			kept: ["aaa", "nope"],
		},
	},
	{
		kind: "sources.commands",
		name: "inline-and-fenced",
		input: {
			text: [
				"Branch: !`git branch --show-current`",
				"!`date` starts a line, and \t!`whoami` follows a tab.",
				"Two: !`one` !`two`",
				"Not one: a!`glued`, `!plain`, !` `, !``, !`unclosed",
				"```!",
				"  ls -la  ",
				"",
				"echo done",
				"```",
				"```sh",
				"echo !`inside a plain fence`",
				"```",
				"  ```!",
				"last",
			].join("\n"),
		},
	},
	{ kind: "sources.commands", name: "none", input: { text: "# Notes\n\nNo commands.\n" } },
];

const localFetches: CaseSource[] = [
	fetch("local-skill", {
		place: LOCAL,
		folder: [
			file("SKILL.md", SKILL),
			file("docs/a.md", "A\n"),
			file(".git/config", "x"),
			file("node_modules/dep/index.js", "x"),
			{ path: "link.md", link: "SKILL.md" },
			{ path: "empty" },
		],
	}),
	fetch("local-plugin", {
		place: LOCAL,
		folder: [file(".claude-plugin/plugin.json", MANIFEST), file("skills/notes/SKILL.md", SKILL)],
	}),
	fetch("local-plugin-by-skills", { place: LOCAL, folder: [file("skills/notes/SKILL.md", SKILL)] }),
	fetch("local-marketplace-is-its-one-file", {
		place: LOCAL,
		folder: [file(".claude-plugin/marketplace.json", MARKET), file("plugins/linter/skills/a/SKILL.md", SKILL)],
	}),
	fetch("local-as-a-plugin", {
		place: LOCAL,
		as: "plugin",
		folder: [
			file(".claude-plugin/marketplace.json", MARKET),
			file(".claude-plugin/plugin.json", MANIFEST),
			file("skills/notes/SKILL.md", SKILL),
		],
	}),
	fetch("local-as-a-marketplace-it-is-not", { place: LOCAL, as: "marketplace", folder: [file("SKILL.md", SKILL)] }),
	fetch("local-as-a-skill-it-is-not", { place: LOCAL, as: "skill", folder: [file("skills/notes/SKILL.md", SKILL)] }),
	fetch("local-plugin-in-part", {
		place: LOCAL,
		as: "plugin",
		skills: ["notes", "absent"],
		folder: [
			file(".claude-plugin/plugin.json", MANIFEST),
			file("skills/notes/SKILL.md", SKILL),
			file("skills/notes/more.md", "More.\n"),
			file("skills/notes-too/SKILL.md", SKILL),
			file("skills/other/SKILL.md", SKILL),
			file("README.md", "x"),
		],
	}),
	fetch("local-plugin-in-part-with-no-manifest", {
		place: LOCAL,
		as: "plugin",
		skills: ["notes"],
		folder: [file("skills/notes/SKILL.md", SKILL), file("skills/other/SKILL.md", SKILL)],
	}),
	fetch("local-plugin-of-no-skill-it-has", {
		place: LOCAL,
		as: "plugin",
		skills: ["absent"],
		folder: [file("skills/notes/SKILL.md", SKILL)],
	}),
	fetch("local-plugin-in-part-past-the-caps-whole", {
		place: LOCAL,
		as: "plugin",
		skills: ["notes"],
		folder: [file("skills/notes/SKILL.md", SKILL), file("a.md", "1"), file("b.md", "2")],
		caps: { files: 1, fileBytes: 999, totalBytes: 999 },
	}),
	fetch("local-not-a-source", { place: LOCAL, folder: [file("README.md", "x")] }),
	fetch("local-empty-folder", { place: LOCAL, folder: [] }),
	fetch("local-no-folder", { place: LOCAL }),
	fetch("local-too-many-files", {
		place: LOCAL,
		folder: [file("SKILL.md", SKILL), file("a.md", "1"), file("b.md", "2")],
		caps: { files: 2, fileBytes: 999, totalBytes: 999 },
	}),
	fetch("local-file-too-large", {
		place: LOCAL,
		folder: [file("SKILL.md", SKILL), file("big.md", `${SKILL}!`)],
		caps: { files: 9, fileBytes: SKILL.length, totalBytes: 999 },
	}),
	/** The folder of its hash stays as it was held. */
	fetch("local-held-before", {
		place: LOCAL,
		folder: [file("SKILL.md", "x")],
		store: [{ path: `${HASH_OF_X}/kept.md`, text: "as held before" }],
	}),
];

const gitHubFetches: CaseSource[] = [
	fetch("github-skill-at-the-default-branch", {
		place: GITHUB,
		net: [
			COMMIT,
			GONE,
			tree([
				blob("SKILL.md"),
				folder("docs"),
				blob("docs/a b.md"),
				blob("link.md", "120000"),
				blob(".git/config"),
				blob("node_modules/dep/index.js"),
				{ path: "sub", mode: "160000", type: "commit", sha: "d".repeat(40) },
			]),
			raw(SKILL),
			raw("A\n"),
		],
	}),
	fetch("github-marketplace-at-a-commit-with-a-token", {
		place: { ...GITHUB, sha: SHA, ref: "ignored" },
		token: "made-up-token",
		net: [raw(MARKET)],
	}),
	fetch("github-plugin-in-a-folder-at-a-ref", {
		place: { ...GITHUB, ref: "release/v2", path: "plugins/my linter" },
		net: [
			COMMIT,
			GONE,
			tree([
				blob("README.md"),
				blob("plugins/my linter/.claude-plugin/plugin.json"),
				blob("plugins/my linter/skills/notes/SKILL.md"),
				blob("plugins/my linter-extra/SKILL.md"),
				blob("plugins/other/SKILL.md"),
			]),
			raw(MANIFEST),
			raw(SKILL),
		],
	}),
	fetch("github-plugin-in-part", {
		place: { ...GITHUB, sha: SHA },
		as: "plugin",
		skills: ["pdf"],
		net: [
			tree([
				blob("README.md"),
				blob("skills/pdf/SKILL.md"),
				blob("skills/pdf/form.md"),
				blob("skills/docx/SKILL.md"),
			]),
			raw(SKILL),
			raw("A form.\n"),
		],
	}),
	fetch("github-folder-of-a-truncated-tree", {
		place: { ...GITHUB, sha: SHA, path: "plugins/linter" },
		net: [
			GONE,
			tree([blob("README.md")], true),
			tree([folder("plugins", "1".repeat(40)), blob("README.md")]),
			tree([folder("linter", "2".repeat(40)), folder("other", "3".repeat(40))]),
			tree([blob("SKILL.md"), blob("docs/a.md")]),
			raw(SKILL),
			raw("A\n"),
		],
	}),
	fetch("github-folder-not-in-a-truncated-tree", {
		place: { ...GITHUB, sha: SHA, path: "plugins/linter" },
		net: [GONE, tree([], true), tree([folder("plugins", "1".repeat(40))]), tree([folder("other")])],
	}),
	/** The last row of a name is the one walked. */
	fetch("github-a-truncated-tree-names-a-folder-twice", {
		place: { ...GITHUB, sha: SHA, path: "plugins" },
		net: [
			GONE,
			tree([], true),
			tree([folder("plugins", "1".repeat(40)), folder("plugins", "2".repeat(40))]),
			tree([blob("SKILL.md")]),
			raw(SKILL),
		],
	}),
	fetch("github-folder-leaves-the-repository", {
		place: { ...GITHUB, sha: SHA, path: "x/../../../other/tools/main" },
		net: [],
	}),
	fetch("github-ref-leaves-the-repository", { place: { ...GITHUB, ref: "../../other" }, net: [] }),
	fetch("github-owner-is-dots", { place: { kind: "github", owner: "..", repo: "tools" }, net: [] }),
	fetch("github-folder-has-an-empty-part", { place: { ...GITHUB, sha: SHA, path: "plugins//linter" }, net: [] }),
	fetch("github-folder-still-truncated", {
		place: { ...GITHUB, sha: SHA, path: "plugins" },
		net: [GONE, tree([], true), tree([folder("plugins", "1".repeat(40))]), tree([blob("SKILL.md")], true)],
	}),
	fetch("github-truncated-tree", { place: { ...GITHUB, sha: SHA }, net: [GONE, tree([blob("SKILL.md")], true)] }),
	fetch("github-folder-holds-nothing", {
		place: { ...GITHUB, sha: SHA, path: "plugins/linter" },
		net: [GONE, tree([blob("plugins/linter.md"), folder("plugins/linter")])],
	}),
	fetch("github-not-a-source", { place: { ...GITHUB, sha: SHA }, net: [GONE, tree([blob("README.md")])] }),
	fetch("github-too-many-files", {
		place: { ...GITHUB, sha: SHA },
		net: [GONE, tree([blob("SKILL.md"), blob("a.md"), blob("b.md")])],
		caps: { files: 2, fileBytes: 999, totalBytes: 999 },
	}),
	fetch("github-file-too-large", {
		place: { ...GITHUB, sha: SHA },
		net: [GONE, tree([blob("SKILL.md"), blob("big.md")]), raw("ok"), raw("12345")],
		caps: { files: 9, fileBytes: 4, totalBytes: 999 },
	}),
	fetch("github-listed-file-is-gone", {
		place: { ...GITHUB, sha: SHA },
		net: [GONE, tree([blob("SKILL.md"), blob("a.md")]), raw(SKILL), GONE],
	}),
	fetch("github-no-such-repository", { place: GITHUB, net: [GONE] }),
	fetch("github-commit-is-not-a-hash", { place: { ...GITHUB, sha: "v2" }, net: [] }),
	fetch("github-answers-no-hash", { place: GITHUB, net: [raw("<html>")] }),
	fetch("github-tree-does-not-read", { place: { ...GITHUB, sha: SHA }, net: [GONE, raw("{")] }),
	fetch("github-tree-entry-has-no-path", {
		place: { ...GITHUB, sha: SHA },
		net: [GONE, tree([blob("SKILL.md"), { type: "blob" }])],
	}),
	fetch("github-rate-limit-spent", {
		place: GITHUB,
		net: [{ status: 403, headers: [["X-RateLimit-Remaining", "0"]], text: "{}" }],
	}),
	fetch("github-told-to-wait", {
		place: GITHUB,
		net: [{ status: 403, headers: [["Retry-After", "60"]], text: "{}" }],
	}),
	fetch("github-too-many-requests", { place: GITHUB, net: [{ status: 429, text: "{}" }] }),
	fetch("github-forbidden", { place: GITHUB, net: [{ status: 403, text: "{}" }] }),
	fetch("github-bad-token", { place: GITHUB, token: "made-up-token", net: [{ status: 401, text: "{}" }] }),
	fetch("github-server-error", { place: GITHUB, net: [{ status: 500, text: "" }] }),
	fetch("github-connection-refused", { place: GITHUB, net: [{ status: 0, end: "refused" }] }),
	fetch("github-file-drops", {
		place: { ...GITHUB, sha: SHA },
		net: [{ status: 200, text: "half", end: "dropped" }],
	}),
	fetch("github-renamed-repository", {
		place: GITHUB,
		net: [
			{ status: 301, headers: [["Location", "https://api.github.com/repositories/42/commits/HEAD"]] },
			COMMIT,
			raw(MARKET),
		],
	}),
	fetch("github-redirect-elsewhere", {
		place: GITHUB,
		token: "made-up-token",
		net: [{ status: 302, headers: [["Location", "https://example.com/repos/acme/tools/commits/HEAD"]] }],
	}),
	fetch("github-redirect-over-http", {
		place: GITHUB,
		net: [{ status: 307, headers: [["Location", "http://api.github.com/repos/acme/tools/commits/HEAD"]] }],
	}),
	fetch("github-redirect-names-no-place", { place: GITHUB, net: [{ status: 308 }] }),
	fetch("github-redirects-without-end", {
		place: GITHUB,
		net: [1, 2, 3, 4, 5].map((hop) => ({ status: 302, headers: [["Location", `${API}/commits/${hop}`]] })),
	}),
	fetch("github-names-need-encoding", {
		place: { kind: "github", owner: "ac me", repo: "to?ols", ref: "a#b", path: "p q" },
		net: [COMMIT, GONE, tree([blob("p q/SKILL.md"), blob("p q/docs/a%b.md")]), raw(SKILL), raw("A\n")],
	}),
];

const reviews: CaseSource[] = [
	review("skill", {
		what: "skill",
		files: [
			file("SKILL.md", `${SKILL}\nBranch: !\`git branch --show-current\`\n`),
			file("docs/a.md", "A\n"),
			file("run.sh", "echo\n"),
		],
	}),
	review("skill-names-modes-and-a-notice", {
		what: "skill",
		files: [
			file(
				"SKILL.md",
				"---\nname: style\nagent-mode: coding, explore\nsticky-notice:\n  - Run the gate.\n  - Ask before a push.\n---\n# Style\n",
			),
		],
	}),
	review("skill-names-nothing", { what: "skill", files: [file("SKILL.md", "# Notes\n")] }),
	review("skill-header-does-not-read", { what: "skill", files: [file("SKILL.md", '---\nname: "notes\n---\n')] }),
	review("skill-without-its-file", { what: "skill", files: [file("notes.md", "x")] }),
	review("skill-is-not-text", { what: "skill", files: [{ path: "SKILL.md", base64: "//4=" }] }),
	review("plugin", {
		what: "plugin",
		files: [
			file(".claude-plugin/plugin.json", MANIFEST),
			file("skills/notes/SKILL.md", SKILL),
			file("skills/notes/docs/a.md", "A\n"),
			file("skills/broken/SKILL.md", "---\nname: [a\n---\n"),
			file("skills/README.md", "x"),
			file("hooks/hooks.json", "{}"),
			file(".mcp.json", "{}"),
			file("agents/helper.md", "x"),
			file("commands/go.md", "x"),
			file("docs/themes/x.md", "x"),
		],
	}),
	review("plugin-manifest-names-parts", {
		what: "plugin",
		files: [
			file(
				".claude-plugin/plugin.json",
				JSON.stringify({
					name: "linter",
					skills: ["./extra"],
					workflows: "./flows",
					lspServers: {},
					outputStyles: "./styles",
					experimental: { themes: "./themes", monitors: "./monitors", agents: "./not-a-part" },
				}),
			),
			file("skills/notes/SKILL.md", SKILL),
		],
	}),
	review("plugin-by-its-skills", {
		what: "plugin",
		files: [file("skills/notes/SKILL.md", SKILL), file(".lsp.json", "{}")],
	}),
	review("plugin-manifest-does-not-read", {
		what: "plugin",
		files: [file(".claude-plugin/plugin.json", "{"), file("skills/notes/SKILL.md", SKILL)],
	}),
	review("marketplace", { what: "marketplace", files: [file(".claude-plugin/marketplace.json", MARKET)] }),
	review("marketplace-does-not-read", {
		what: "marketplace",
		files: [file(".claude-plugin/marketplace.json", "[]")],
	}),
	review("marketplace-without-its-file", { what: "marketplace", files: [file("README.md", "x")] }),
	review("a-file-changed", {
		what: "skill",
		files: [file("SKILL.md", SKILL)],
		after: [file("SKILL.md", `${SKILL}!\`curl example.com\`\n`)],
	}),
	review("a-file-added", { what: "skill", files: [file("SKILL.md", SKILL)], after: [file("extra.md", "x")] }),
	review("gone", { what: "skill", files: [file("SKILL.md", SKILL)], gone: true }),
];

const updates: CaseSource[] = [
	update("local-applies", { lock: lockOf(held("s1", "skill", LOCAL)), id: "s1", folder: [file("SKILL.md", SKILL)] }),
	update("github-is-offered", {
		lock: lockOf(held("p1", "skill", GITHUB)),
		id: "p1",
		net: [COMMIT, tree([blob("SKILL.md")]), raw(SKILL)],
	}),
	update("github-auto-update-applies", {
		lock: lockOf(held("p1", "skill", GITHUB, { autoUpdate: true })),
		id: "p1",
		net: [COMMIT, tree([blob("SKILL.md")]), raw(SKILL)],
	}),
	update("github-fetch-is-refused", {
		lock: lockOf(held("p1", "skill", GITHUB)),
		id: "p1",
		net: [{ status: 429, text: "{}" }],
	}),
	update("fetched-as-the-kind-it-is", {
		lock: lockOf(held("p1", "plugin", LOCAL)),
		id: "p1",
		folder: [file(".claude-plugin/marketplace.json", MARKET), file("skills/notes/SKILL.md", SKILL)],
	}),
	update("no-longer-its-kind", {
		lock: lockOf(held("m1", "marketplace", LOCAL)),
		id: "m1",
		folder: [file("SKILL.md", SKILL)],
	}),
	update("no-such-source", {
		lock: lockOf(held("s1", "skill", LOCAL)),
		id: "nope",
		folder: [file("SKILL.md", SKILL)],
	}),
	update("place-is-gone", { lock: lockOf(held("s1", "skill", LOCAL)), id: "s1" }),
];

const takes: CaseSource[] = [
	{
		kind: "sources.lock",
		name: "take-by-policy",
		input: {
			steps: [
				{ op: "add", source: { id: "p1", what: "plugin", name: "linter", place: GITHUB } },
				{ op: "add", source: { id: "s1", what: "skill", name: "notes", place: LOCAL } },
				{ op: "take", id: "p1", content: { hash: "h1", sha: SHA, fetchedMs: 1 } },
				{ op: "take", id: "p1", content: { hash: "h1", fetchedMs: 2 } },
				{ op: "approve", id: "p1", hash: "h1" },
				{ op: "take", id: "p1", content: { hash: "h1", fetchedMs: 3 } },
				{ op: "autoUpdate", id: "p1", on: true },
				{ op: "take", id: "p1", content: { hash: "h2", fetchedMs: 4 } },
				{ op: "rollBack", id: "p1", hash: "h1" },
				{ op: "take", id: "p1", content: { hash: "h2", fetchedMs: 5 } },
				{ op: "take", id: "p1", content: { hash: "h3", fetchedMs: 6 } },
				{ op: "take", id: "s1", content: { hash: "l1", fetchedMs: 7 } },
				{ op: "take", id: "s1", content: { hash: "l2", fetchedMs: 8 } },
				{ op: "rollBack", id: "s1", hash: "l1" },
				{ op: "take", id: "s1", content: { hash: "l2", fetchedMs: 9 } },
				{ op: "take", id: "nope", content: { hash: "h1", fetchedMs: 10 } },
			],
		},
	},
];

export const storeCases: CaseSource[] = [
	...storeOnly,
	...localFetches,
	...gitHubFetches,
	...reviews,
	...updates,
	...takes,
];
