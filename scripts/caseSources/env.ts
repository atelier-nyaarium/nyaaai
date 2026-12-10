// Environment cases.

import type { CaseSource } from "../caseAdapter";

export const envCases: CaseSource[] = [
	{
		kind: "env.shell",
		name: "shell-denied",
		input: { base: { Path: "one", PATH: "two", Home: "three" }, deny: ["path"] },
	},
	{
		kind: "env.shell",
		name: "shell-all",
		input: { base: { A: "1", b: "2" }, deny: [] },
	},
	{
		kind: "env.cli",
		name: "cli-posix",
		input: {
			base: { PATH: "/bin", Path: "/alt", HOME: "/home/u" },
			kept: ["HOME", "Path", "PATH", "MISSING"],
			extras: { TERM: "xterm", SECRET: "s" },
			deny: ["secret"],
			windows: false,
		},
	},
	{
		kind: "env.cli",
		name: "cli-windows",
		input: {
			base: { PATH: "bin", Path: "alt", User: "u" },
			kept: ["Path", "PATH", "User", "Missing"],
			extras: { Secret: "s", Lang: "en" },
			deny: ["secret"],
			windows: true,
		},
	},
	{
		kind: "env.cli",
		name: "cli-extra-over-kept",
		input: {
			base: { Path: "kept", HOME: "/home/u" },
			kept: ["Path", "HOME"],
			extras: { PATH: "marker", path: "later", HOME: "/x" },
			deny: [],
			windows: true,
		},
	},
	{
		kind: "env.cli",
		name: "cli-extra-over-kept-posix",
		input: {
			base: { Path: "kept", HOME: "/home/u" },
			kept: ["Path", "HOME"],
			extras: { PATH: "marker", HOME: "/x" },
			deny: [],
			windows: false,
		},
	},
];
