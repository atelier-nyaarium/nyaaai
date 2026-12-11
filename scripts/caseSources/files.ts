import { base64Encode } from "@nyaaai/contract/base64";
import { utf8Bytes } from "@nyaaai/contract/text";
import type { TreeEntry } from "@nyaaai/testkit/tree";
import type { CaseSource } from "../caseAdapter";

////////////////////////////////
//  Fixtures

const b64 = (...parts: (string | number[])[]): string =>
	base64Encode(Uint8Array.from(parts.flatMap((part) => (typeof part === "string" ? [...utf8Bytes(part)] : part))));

const BOM = [0xef, 0xbb, 0xbf];

const SOURCE = "export const LIMIT = 1;\n\nexport function decide() {\n\treturn 1;\n}\n";

const lines = (...each: string[]): string => each.map((line) => `${line}\n`).join("");

const call = (tool: string, input: unknown, more: { room?: number; plant?: TreeEntry[] } = {}) => ({
	tool,
	input,
	...more,
});

const read = (file: string, more: { offset?: number; limit?: number } = {}, room?: number) =>
	call("read_file", { file, ...more }, room === undefined ? {} : { room });

const edit = (file: string, oldText: string, newText: string, replaceAll?: true) =>
	call("edit_file", { file, oldText, newText, ...(replaceAll ? { replaceAll } : {}) });

const write = (file: string, text: string) => call("write_file", { file, text });

const create = (file: string, text: string) => call("create_file", { file, text });

const remove = (file: string) => call("delete_file", { file });

const grep = (pattern: string, more: { path?: string; limit?: number } = {}) => call("grep", { pattern, ...more });

const pack = (name: string, input: Record<string, unknown>): CaseSource => ({ kind: "files.pack", name, input });

////////////////////////////////
//  Cases

const sha256: CaseSource[] = [
	{
		kind: "files.sha256",
		name: "vectors",
		input: {
			inputs: [
				b64(""),
				b64("abc"),
				b64("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
				b64(
					"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu",
				),
				b64("a".repeat(55)),
				b64("a".repeat(56)),
				b64("a".repeat(63)),
				b64("a".repeat(64)),
				b64("a".repeat(65)),
				b64("a".repeat(1000)),
				b64([0x00, 0xff, 0x80]),
			],
		},
	},
];

const decode: CaseSource[] = [
	{
		kind: "files.decode",
		name: "readers-and-writers",
		input: {
			files: [
				{ base64: b64(BOM, "one\r\ntwo\r\n") },
				{ base64: b64("one\ntwo\n") },
				{ base64: b64("ok", [0xc3, 0x28]) },
				{ base64: b64("a", [0], "b") },
				{ base64: b64("one\r\ntwo\n") },
				{ base64: b64("one\rtwo") },
				{ base64: b64("abcde"), maxBytes: 4 },
				{ base64: b64("abcd"), maxBytes: 4 },
				{ base64: b64("") },
				{},
				{ base64: b64("no line ending") },
				{ base64: b64("a\n\nb\n") },
				{ base64: b64("a\n\n") },
				{ base64: b64(BOM) },
				{ base64: b64("x\r\n") },
				{ base64: b64("caf\u{e9}\n\u{1f600}\n") },
				{ base64: b64("a", [0xed, 0xa0, 0x80]) },
				{ base64: b64([0xc0, 0x80]) },
				{ base64: b64("tab\there\n") },
			],
		},
	},
];

const image: CaseSource[] = [
	{
		kind: "files.image",
		name: "endings-and-refusals",
		input: {
			edits: [
				{ text: "one\nthree\n", like: b64(BOM, "one\r\ntwo\r\n") },
				{ text: "one\r\ntwo\n" },
				{ text: "a\u{0}b" },
				{ text: "abcde", maxBytes: 4 },
				{ text: "abcd", maxBytes: 4 },
				{ text: "x\n", like: b64("a\nb\n") },
				{ text: "x\r\ny\r\n", like: b64("a\nb\n") },
				{ text: "x\ny", like: b64("a\r\nb") },
				{ text: "new" },
				{ text: "x\n", like: b64("abc") },
				{ text: "caf\u{e9}", like: b64(BOM, "abc") },
				{ text: "x\n", like: b64("a\r\nb\n") },
			],
		},
	},
];

const glob: CaseSource[] = [
	{
		kind: "files.glob",
		name: "globs",
		input: {
			checks: [
				{ pattern: "*.ts", path: "a.ts" },
				{ pattern: "*.ts", path: "src/a.ts" },
				{ pattern: "**/*.ts", path: "a.ts" },
				{ pattern: "**/*.ts", path: "src/a.ts" },
				{ pattern: "**/*.ts", path: "src/deep/a.ts" },
				{ pattern: "src/**", path: "src" },
				{ pattern: "src/**", path: "src/a.ts" },
				{ pattern: "src/**", path: "src/deep/a.ts" },
				{ pattern: "src/**", path: "srcs/a.ts" },
				{ pattern: "src/**/x.ts", path: "src/x.ts" },
				{ pattern: "src/**/x.ts", path: "src/a/b/x.ts" },
				{ pattern: "src/*/x", path: "src/a/x" },
				{ pattern: "src/*/x", path: "src/a/b/x" },
				{ pattern: "a*b", path: "ab" },
				{ pattern: "a*b", path: "axxb" },
				{ pattern: "a*b", path: "a/b" },
				{ pattern: "**", path: "any/deep/path" },
				{ pattern: "**", path: "" },
				{ pattern: "*.TS", path: "a.ts" },
				{ pattern: "\u{c9}.ts", path: "\u{e9}.ts" },
				{ pattern: "a?c", path: "abc" },
				{ pattern: "a?c", path: "a?c" },
				{ pattern: "a.ts", path: "abts" },
				{ pattern: "a[b].ts", path: "a[b].ts" },
				{ pattern: "**/node", path: "node" },
				{ pattern: "**/node", path: "a/b/node" },
				{ pattern: "**/node", path: "a/b/xnode" },
				{ pattern: "a/**/b/**/c", path: "a/b/c" },
				{ pattern: "a/**/b/**/c", path: "a/x/b/y/z/c" },
				{ pattern: "*", path: "" },
				{ pattern: "***", path: "a/b" },
				{ pattern: "a/", path: "a" },
			],
		},
	},
	{
		kind: "files.glob",
		name: "names",
		input: {
			checks: [
				{ name: true, pattern: "foo", path: "src/foo.ts" },
				{ name: true, pattern: "foo", path: "foo/bar.ts" },
				{ name: true, pattern: "FOO", path: "src/foo.ts" },
				{ name: true, pattern: "*.ts", path: "src/a.ts" },
				{ name: true, pattern: "*.ts", path: "src/a.tsx" },
				{ name: true, pattern: "a*", path: "src/ba.ts" },
				{ name: true, pattern: "src/a", path: "src/a.ts" },
				{ name: true, pattern: "src/a", path: "x/src/a.ts" },
				{ name: true, pattern: "src/*.ts", path: "src/a.ts" },
				{ name: true, pattern: "src/*.ts", path: "x/src/a.ts" },
				{ name: true, pattern: "**/a.ts", path: "x/src/a.ts" },
				{ name: true, pattern: "caf\u{e9}", path: "notes/caf\u{e9}.txt" },
				{ name: true, pattern: "CAF\u{c9}", path: "notes/caf\u{e9}.txt" },
				{ name: true, pattern: ".git", path: ".git/config" },
				{ name: true, pattern: "config", path: ".git/config" },
			],
		},
	},
];

const page: CaseSource[] = [
	{
		kind: "files.page",
		name: "edges",
		input: {
			text: lines("a", "b", "c", "d", "e"),
			pages: [
				{},
				{ offset: 2, limit: 2 },
				{ offset: 5 },
				{ offset: 6 },
				{ offset: 9 },
				{ limit: 1 },
				{ offset: 4, limit: 10 },
			],
		},
	},
	{ kind: "files.page", name: "empty", input: { text: "", pages: [{}, { offset: 2 }] } },
	{ kind: "files.page", name: "crlf-no-last-ending", input: { text: "a\r\nb\rc\r\nd", pages: [{}] } },
	{
		kind: "files.page",
		name: "default-limit",
		input: {
			text: lines(...Array.from({ length: 2001 }, (_, at) => `${at + 1}`)),
			pages: [{ offset: 1999, limit: 5 }, {}],
		},
	},
];

const commit: CaseSource[] = [
	{
		kind: "files.commit",
		name: "writes-in-order",
		input: {
			tree: [{ path: "a.txt", text: "zero\n" }],
			acts: [
				{ kind: "write", file: "a.txt", text: "one\n" },
				{ kind: "write", file: "a.txt", text: "two\n" },
				{ kind: "write", file: "a.txt", text: "three\n" },
			],
			together: true,
		},
	},
	{
		kind: "files.commit",
		name: "creates-at-once",
		input: {
			tree: [],
			acts: [
				{ kind: "create", file: "new/n.txt", text: "first" },
				{ kind: "create", file: "new/n.txt", text: "second" },
			],
			together: true,
		},
	},
	{
		kind: "files.commit",
		name: "refusals",
		input: {
			tree: [
				{ path: "root/a.txt", text: "a\n" },
				{ path: "root/dir/inner.txt", text: "x" },
				{ path: "root/src/b.ts", text: "b\n" },
				{ path: "root/in", link: "src" },
				{ path: "root/out", link: "../outside" },
				{ path: "root/mixed.txt", text: "a\r\nb\n" },
				{ path: "outside/x.txt", text: "x" },
			],
			root: "root",
			acts: [
				{ kind: "create", file: "a.txt", text: "again" },
				{ kind: "delete", file: "gone.txt" },
				{ kind: "write", file: "gone.txt", text: "x" },
				{ kind: "write", file: "dir", text: "x" },
				{ kind: "create", file: "dir", text: "x" },
				{ kind: "create", file: "a.txt/under", text: "x" },
				{ kind: "write", file: "in/b.ts", text: "x" },
				{ kind: "write", file: "out/x.txt", text: "y" },
				{ kind: "create", file: "out/new.txt", text: "y" },
				{ kind: "write", file: "mixed.txt", text: "x\n" },
				{ kind: "delete", file: "dir" },
			],
		},
	},
	{
		kind: "files.commit",
		name: "lands",
		input: {
			tree: [{ path: "bom.txt", base64: b64(BOM, "a\r\nb\r\n") }],
			acts: [
				{ kind: "write", file: "bom.txt", text: "c\nd\n" },
				{ kind: "create", file: "deep/er/c.txt", text: "c" },
				{ kind: "delete", file: "deep/er/c.txt" },
			],
		},
	},
];

const tree: TreeEntry[] = [
	{ path: "src/a.ts", text: SOURCE },
	{ path: "src/b.ts", text: lines("alpha", "beta", "gamma") },
];

const packs: CaseSource[] = [
	pack("read-edit-write-delete", {
		tree,
		calls: [
			read("src/a.ts"),
			edit("src/a.ts", "return 1;", "return 2;"),
			write("src/a.ts", "export const LIMIT = 3;\n"),
			read("src/a.ts"),
			remove("src/a.ts"),
			remove("src/a.ts"),
			read("src/a.ts"),
		],
	}),
	pack("writes-need-current-reads", {
		tree,
		calls: [
			write("src/a.ts", "x\n"),
			edit("src/a.ts", "return 1", "return 2"),
			remove("src/a.ts"),
			read("src/a.ts"),
			edit("src/a.ts", "return 1", "return 2"),
			edit("src/a.ts", "return 2", "return 3"),
			call(
				"edit_file",
				{ file: "src/a.ts", oldText: "LIMIT = 1", newText: "LIMIT = 4" },
				{
					plant: [
						{
							path: "src/a.ts",
							text: SOURCE.replace("return 1", "return 3").replace("LIMIT = 1", "LIMIT = 9"),
						},
					],
				},
			),
			remove("src/a.ts"),
			read("src/a.ts"),
			edit("src/a.ts", "LIMIT = 9", "LIMIT = 4"),
		],
	}),
	pack("exact-edits", {
		tree: [{ path: "src/c.ts", text: "one\r\ntwo\r\none\r\n" }],
		calls: [
			read("src/c.ts"),
			edit("src/c.ts", "three", "3"),
			edit("src/c.ts", "one", "1"),
			edit("src/c.ts", "two", "two"),
			edit("src/c.ts", "one", "1", true),
			edit("src/c.ts", "two\n1", "2\n1"),
			edit("src/c.ts", "1\r\n2", "x"),
		],
	}),
	pack("partial-reads", {
		tree: [
			{ path: "src/short.ts", text: lines("a", "b", "c") },
			{ path: "empty.txt", text: "" },
		],
		calls: [
			read("empty.txt", { offset: 2 }),
			write("empty.txt", "x\n"),
			read("src/short.ts", { offset: 2, limit: 1 }),
			write("src/short.ts", "x\n"),
			edit("src/short.ts", "b", "B"),
			write("src/short.ts", "x\n"),
			read("src/short.ts", { offset: 1, limit: 2 }),
			read("src/short.ts", { offset: 3 }),
			write("src/short.ts", "x\n"),
			read("src/short.ts"),
			write("src/short.ts", "x\n"),
			remove("src/short.ts"),
		],
	}),
	pack("pages", {
		tree: [
			{ path: "src/short.ts", text: lines("a", "b", "c", "d", "e") },
			{ path: "empty.txt", text: "" },
			{ path: "two.txt", text: lines("one", "two") },
			{ path: "long.txt", text: lines(...Array.from({ length: 30 }, (_, at) => `line ${at + 1}`)) },
		],
		calls: [
			read("src/short.ts", { offset: 2, limit: 2 }),
			read("src/short.ts", { offset: 9 }),
			edit("src/short.ts", "a", "A"),
			read("src/short.ts", { offset: 5 }),
			read("empty.txt"),
			write("empty.txt", "now\n"),
			read("src/short.ts", { offset: 1 }, 140),
			write("src/short.ts", "x\n"),
			read("src/short.ts", {}, 1),
			read("two.txt", {}, 1),
			read("long.txt", { offset: 3 }, 200),
			edit("long.txt", "line 4\n", "line four\n"),
			write("long.txt", "x\n"),
		],
	}),
	pack("endings-and-bom", {
		tree: [
			{ path: "bom.ts", base64: b64(BOM, "one\r\ntwo\r\n") },
			{ path: "mixed.ts", text: "one\r\ntwo\n" },
			{ path: "bare.ts", text: "one" },
		],
		calls: [
			read("bom.ts"),
			edit("bom.ts", "two", "three"),
			write("bom.ts", "a\nb\n"),
			read("mixed.ts"),
			edit("mixed.ts", "two", "2"),
			write("mixed.ts", "fixed\n"),
			read("bare.ts"),
			write("bare.ts", "one\ntwo\n"),
		],
	}),
	pack("creates", {
		tree: [
			{ path: "a.txt", text: "a\n" },
			{ path: "dir/inner.txt", text: "x" },
		],
		calls: [
			create("new/deep/c.ts", "c\n"),
			edit("new/deep/c.ts", "c", "d"),
			write("new/deep/c.ts", "e\n"),
			create("new/deep/c.ts", "again"),
			create("a.txt/under.txt", "x"),
			create("dir", "x"),
			create("../escape.txt", "x"),
			create("bad.txt", "a\r\nb\n"),
			create("nul.txt", "a\u{0}b"),
			create("empty.txt", ""),
		],
	}),
	pack("links", {
		tree: [
			{ path: "root/src/sub/c.ts", text: "c\n" },
			{ path: "root/src/b.ts", text: "b\n" },
			{ path: "root/in", link: "src/sub" },
			{ path: "root/out", link: "../outside" },
			{ path: "root/dangling", link: "nowhere" },
			{ path: "root/whole", link: "$TMP/root" },
			{ path: "outside/x.txt", text: "x" },
		],
		root: "root",
		calls: [
			read("in/c.ts"),
			read("in/../b.ts"),
			read("out/x.txt"),
			read("dangling"),
			read("dangling/x.txt"),
			read("whole/src/b.ts"),
			read("../outside/x.txt"),
			list("."),
			list("in"),
			list("out"),
			call("find_files", { pattern: "c.ts" }),
			grep("x", { path: "out" }),
			edit("in/c.ts", "c", "d"),
			create("out/new.txt", "x"),
			create("dangling", "x"),
			create("in/new.ts", "n"),
		],
	}),
	pack("classes", {
		tree: [
			{ path: "plain.txt", text: "token here\n" },
			{ path: "redact.txt", text: "token here\n" },
			{ path: "omit.txt", text: "token here\n" },
			{ path: "unanswered.txt", text: "token here\n" },
			{ path: "seen.txt", link: "omit.txt" },
		],
		classes: { "redact.txt": "redact", "omit.txt": "omit", "unanswered.txt": "unanswered", "new.txt": "redact" },
		calls: [
			read("seen.txt"),
			list("omit.txt"),
			list("new.txt"),
			list("."),
			call("find_files", { pattern: "*.txt" }),
			grep("token"),
			grep("token", { path: "redact.txt" }),
			grep("token", { path: "new.txt" }),
			read("new.txt"),
			remove("new.txt"),
			read("plain.txt"),
			read("redact.txt"),
			read("omit.txt"),
			read("unanswered.txt"),
			read("missing.txt"),
			write("redact.txt", "x\n"),
			edit("omit.txt", "token", "t"),
			remove("unanswered.txt"),
			create("new.txt", "x"),
			create("other.txt", "x"),
		],
	}),
	pack("grep", {
		tree: [
			{ path: "src/a.ts", text: lines("const Alpha = 1;", "alpha beta alpha", "\u{1f600}x alpha") },
			{ path: "src/b.ts", text: lines("none") },
			{ path: "long.txt", text: `${"x".repeat(10_050)}needle\n${"y".repeat(400)}needle${"z".repeat(400)}\n` },
			{ path: "paths.txt", text: lines("/usr/bin", "/api/v1/users", "/a/q", "//") },
			{ path: "bin.dat", base64: b64("alpha", [0], "alpha") },
			{ path: "latin.txt", base64: b64([0x61, 0x6c, 0x70, 0x68, 0x61, 0xe9]) },
		],
		calls: [
			grep("alpha"),
			grep("Alpha"),
			grep("/ALPHA/i"),
			grep("al.ha", { path: "src" }),
			grep("x alpha", { path: "src/a.ts" }),
			grep("alpha", { limit: 1 }),
			grep("alpha", { limit: 2 }),
			grep("/needle/"),
			grep("needle"),
			grep("/usr/bin"),
			grep("/api/v1/users"),
			grep("/a/q"),
			grep("//"),
			grep("("),
			grep("alpha", { path: "missing" }),
		],
	}),
	pack("caps", {
		tree: [
			{ path: "a/one.txt", text: "hit\n" },
			{ path: "a/two.txt", text: "hit\n" },
			{ path: "b/three.txt", text: "hit\n" },
			{ path: "big.txt", text: "hit hit hit hit\n" },
		],
		caps: { fileBytes: 8, foundFiles: 2, grepBytes: 9 },
		calls: [
			read("big.txt"),
			read("a/one.txt"),
			write("a/one.txt", "too long now\n"),
			create("c.txt", "too long now\n"),
			call("find_files", { pattern: "*.txt" }),
			grep("hit"),
		],
	}),
	pack("walk-cap", {
		tree: [
			{ path: "a/one.txt", text: "hit\n" },
			{ path: "b/two.txt", text: "hit\n" },
		],
		caps: { walkEntries: 3 },
		calls: [call("find_files", { pattern: "*.txt" }), grep("hit")],
	}),
	pack("skips", {
		tree: [
			{ path: "src/keep.ts", text: "hit\n" },
			{ path: "src/gen/out.ts", text: "hit\n" },
			{ path: "src/skip.ts", text: "hit\n" },
			{ path: "node_modules/pkg/index.ts", text: "hit\n" },
			{ path: ".git/config", text: "hit\n" },
		],
		ignored: ["src/gen", "src/skip.ts"],
		calls: [
			call("find_files", { pattern: "*.ts" }),
			grep("hit"),
			call("find_files", { pattern: "config" }),
			call("find_files", { pattern: ".git/config" }),
			grep("hit", { path: ".git" }),
			read("src/skip.ts"),
			read("node_modules/pkg/index.ts"),
			list("src"),
		],
	}),
	pack("lists", {
		tree: [
			{ path: "src/b.ts", text: "b" },
			{ path: "src/A.ts", text: "a" },
			{ path: "src/sub/c.ts", text: "c" },
			{ path: "src/link", link: "sub" },
		],
		calls: [list("src"), list("src/b.ts"), list("missing"), list("src/link"), list("..")],
	}),
];

function list(folder: string) {
	return call("list_folder", { folder });
}

const descriptors: CaseSource[] = [{ kind: "files.descriptors", name: "pack", input: {} }];

const refusals: CaseSource[] = [
	{
		kind: "files.refusals",
		name: "every",
		input: { path: "src/a.ts", count: 3, bytes: 5000000, limit: 4194304, reason: "Unclosed group.", code: "EIO" },
	},
];

export const fileCases: CaseSource[] = [
	...sha256,
	...decode,
	...image,
	...glob,
	...page,
	...commit,
	...packs,
	...descriptors,
	...refusals,
];
