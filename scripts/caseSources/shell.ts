// Shell line cases.

import type { CaseSource } from "../caseAdapter";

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
];
