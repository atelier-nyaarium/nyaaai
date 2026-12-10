// Windows launch line and shell cases.

import type { CaseSource } from "../caseAdapter";

export const windowsCases: CaseSource[] = [
	{
		kind: "windows.launchLine",
		name: "shim-through-cmd",
		input: {
			program: "C:\\npm\\codex.cmd",
			args: ["app-server", "", 'a "b"', "50%"],
			windows: true,
			comSpec: "cmd.exe",
		},
	},
	{
		kind: "windows.launchLine",
		name: "exe-direct",
		input: { program: "C:\\bin\\tool.exe", args: ["-p"], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "shim-not-windows",
		input: { program: "C:\\bin\\tool.cmd", args: ["x"], windows: false, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "shim-upper",
		input: { program: "C:\\bin\\Tool.CMD", args: ["a"], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "bat",
		input: { program: "C:\\bin\\run.bat", args: [], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "trailing-backslashes",
		input: { program: "C:\\bin\\tool.cmd", args: ["C:\\out\\"], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "backslash-quote",
		input: { program: "C:\\bin\\tool.cmd", args: ['a\\"b'], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.launchLine",
		name: "caret-amp",
		input: { program: "C:\\bin\\tool.cmd", args: ["a^b", "c&d"], windows: true, comSpec: "cmd.exe" },
	},
	{
		kind: "windows.shell",
		name: "preferred",
		input: { env: {}, exists: ["C:\\tools\\bash.exe"], preferred: "C:\\tools\\bash.exe" },
	},
	{
		kind: "windows.shell",
		name: "preferred-under-systemroot",
		input: {
			env: { SystemRoot: "C:\\Windows" },
			exists: ["C:\\Windows\\System32\\bash.exe"],
			preferred: "C:\\Windows\\System32\\bash.exe",
		},
	},
	{
		kind: "windows.shell",
		name: "preferred-missing",
		input: { env: {}, exists: [], preferred: "C:\\no\\bash.exe" },
	},
	{
		kind: "windows.shell",
		name: "program-files",
		input: {
			env: { ProgramFiles: "C:\\Program Files" },
			exists: ["C:\\Program Files\\Git\\bin\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "program-files-x86",
		input: {
			env: { "ProgramFiles(x86)": "C:\\Program Files (x86)" },
			exists: ["C:\\Program Files (x86)\\Git\\bin\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "local-appdata-git",
		input: {
			env: { LOCALAPPDATA: "C:\\Users\\u\\AppData\\Local" },
			exists: ["C:\\Users\\u\\AppData\\Local\\Programs\\Git\\bin\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "path-git-parent",
		input: {
			env: { Path: "C:\\Program Files\\Git\\cmd" },
			exists: ["C:\\Program Files\\Git\\cmd\\git.exe", "C:\\Program Files\\Git\\bin\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "path-bash",
		input: { env: { PATH: "C:\\tools" }, exists: ["C:\\tools\\bash.exe"] },
	},
	{
		kind: "windows.shell",
		name: "path-systemroot",
		input: {
			env: { SystemRoot: "C:\\Windows", PATH: "C:\\Windows\\System32" },
			exists: ["C:\\Windows\\System32\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "path-windowsapps",
		input: {
			env: {
				LOCALAPPDATA: "C:\\Users\\u\\AppData\\Local",
				PATH: "C:\\Users\\u\\AppData\\Local\\Microsoft\\WindowsApps",
			},
			exists: ["C:\\Users\\u\\AppData\\Local\\Microsoft\\WindowsApps\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "path-mixed-case",
		input: { env: { pAtH: "C:\\tools" }, exists: ["C:\\tools\\bash.exe"] },
	},
	{
		kind: "windows.shell",
		name: "path-trailing",
		input: { env: { PATH: "C:\\tools\\" }, exists: ["C:\\tools\\bash.exe"] },
	},
	{
		kind: "windows.shell",
		name: "path-first-accepted",
		input: {
			env: { SystemRoot: "C:\\Windows", PATH: "C:\\Windows\\System32;C:\\tools" },
			exists: ["C:\\Windows\\System32\\bash.exe", "C:\\tools\\bash.exe"],
		},
	},
	{
		kind: "windows.shell",
		name: "nothing",
		input: { env: {}, exists: [] },
	},
	{
		kind: "windows.shell",
		name: "nothing-systemroot",
		input: { env: { SystemRoot: "C:\\Windows" }, exists: [] },
	},
];
