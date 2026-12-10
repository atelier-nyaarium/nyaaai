import { describe, expect, it } from "bun:test";
import type { ChildProcess } from "node:child_process";
import { EventEmitter } from "node:events";
import { PassThrough } from "node:stream";
import { parseJson } from "@nyaaai/contract/json";
import { type ContainedRuntime, launchContained } from "../contained";
import type { LaunchSpec } from "../spawn";
import type { Sink, Stream } from "../spool";

////////////////////////////////
//  Fixtures

class Held implements Sink {
	readonly parts: Array<[Stream, string]> = [];
	readonly finished: Stream[] = [];

	push(stream: Stream, bytes: Uint8Array): void {
		this.parts.push([stream, new TextDecoder().decode(bytes)]);
	}

	finish(stream: Stream): void {
		this.finished.push(stream);
	}

	text(stream: Stream): string {
		return this.parts
			.filter(([held]) => held === stream)
			.map(([, text]) => text)
			.join("");
	}
}

interface Fake {
	child: ChildProcess;
	control: PassThrough;
	status: PassThrough;
	stdout: PassThrough;
	stderr: PassThrough;
	stdin: PassThrough;
	kills: number;
}

function fake(): Fake {
	const stdin = new PassThrough();
	const stdout = new PassThrough();
	const stderr = new PassThrough();
	const control = new PassThrough();
	const status = new PassThrough();
	const held: Fake = {
		child: undefined as unknown as ChildProcess,
		control,
		status,
		stdout,
		stderr,
		stdin,
		kills: 0,
	};
	held.child = Object.assign(new EventEmitter(), {
		pid: 42,
		stdin,
		stdout,
		stderr,
		stdio: [stdin, stdout, stderr, control, status],
		kill: () => {
			held.kills += 1;
			return true;
		},
	}) as unknown as ChildProcess;
	return held;
}

const runtime = (): ContainedRuntime => ({ bun: "bun.exe", launcher: "launcher.mjs" });

const spec = (): LaunchSpec => ({
	program: "cli.exe",
	args: ["--serve"],
	cwd: "C:\\work",
	env: { PATH: "C:\\bin" },
	stdin: "pipe",
});

////////////////////////////////
//  Tests

describe("contained launch", () => {
	it("hands the launch over and reports the child's exit", async () => {
		const f = fake();
		const sink = new Held();
		const pending = launchContained({ ...spec(), sink }, runtime(), {
			spawn: () => f.child,
			startMs: 1_000,
		});
		f.child.emit("spawn");

		expect(parseJson(f.control.read()?.toString("utf8") ?? "")).toEqual({
			program: "cli.exe",
			args: ["--serve"],
			cwd: "C:\\work",
			env: { PATH: "C:\\bin" },
			verbatim: false,
		});

		f.status.write('{"type":"started"}\n');
		const launched = await pending;
		f.stdout.write("hello");
		f.status.write('{"type":"exit","code":3,"signal":null}\n');
		f.child.emit("close", 3, null);

		expect(await launched.exited).toEqual({ code: 3, signal: null });
		expect(sink.text("out")).toBe("hello");
	});

	it("reports that nothing contained the child", async () => {
		const f = fake();
		const pending = launchContained(spec(), runtime(), { spawn: () => f.child });
		f.status.write('{"type":"unavailable","reason":"no job"}\n');
		const launched = await pending;

		expect(await launched.exited).toEqual({ unstarted: "uncontained" });
		expect(f.kills).toBe(1);
	});

	it("reports a child that could not start", async () => {
		const f = fake();
		const pending = launchContained(spec(), runtime(), { spawn: () => f.child });
		f.status.write('{"type":"failed","message":"missing"}\n');
		const launched = await pending;

		expect(await launched.exited).toEqual({ unstarted: "failed", message: "missing" });
		expect(f.kills).toBe(1);
	});

	it("gives up when the launcher says nothing", async () => {
		const f = fake();
		const launched = await launchContained(spec(), runtime(), { spawn: () => f.child, startMs: 20 });

		expect(await launched.exited).toEqual({ unstarted: "uncontained" });
		expect(f.kills).toBe(1);
	});
});
