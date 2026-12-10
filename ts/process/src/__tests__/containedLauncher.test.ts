import { describe, expect, test } from "bun:test";
import { EventEmitter } from "node:events";
import type { ContainedLaunch, LauncherStatus } from "../contained";
import { type JobApi, type JobChild, type JobControl, type JobHandle, runJobLauncher } from "../containedLauncher";

////////////////////////////////
//  Fixtures

const SPEC: ContainedLaunch = {
	program: "cli.exe",
	args: ["--serve"],
	cwd: "C:\\workspace",
	env: { PATH: "C:\\bin" },
	verbatim: false,
};

function harness(options: { fail?: string; holdStarted?: boolean } = {}) {
	const calls: string[] = [];
	const statuses: LauncherStatus[] = [];
	const closes: (() => void)[] = [];
	const startedFlush = Promise.withResolvers<void>();
	const child = new EventEmitter();
	const control: JobControl = {
		receive: async () => SPEC,
		onClose(listener) {
			closes.push(listener);
		},
		async write(status) {
			statuses.push(status);
			if (options.holdStarted && status.type === "started") await startedFlush.promise;
		},
	};
	const api: JobApi = {
		create() {
			calls.push("create");
			return 7 as unknown as JobHandle;
		},
		setKillOnClose() {
			calls.push("killOnClose");
			if (options.fail === "limit") throw new Error("limit");
		},
		assignSelf() {
			calls.push("assignSelf");
			if (options.fail === "assign") throw new Error("assign");
		},
		terminate(_job, code) {
			calls.push(`terminate:${code}`);
		},
		close() {
			calls.push("close");
		},
	};
	const start = (spec: ContainedLaunch): JobChild => {
		calls.push(`spawn:${spec.program}:${spec.args.join(" ")}`);
		if (options.fail === "spawn") throw new Error("spawn");
		return child as unknown as JobChild;
	};
	return { calls, statuses, closes, child, control, api, start, releaseStarted: startedFlush.resolve };
}

////////////////////////////////
//  Tests

describe("Windows job launcher", () => {
	test("assigns the launcher before starting the CLI and terminates the job with its exit code", async () => {
		const h = harness();
		const running = runJobLauncher(h.control, h.api, h.start);
		await new Promise<void>((resolve) => setImmediate(resolve));
		h.child.emit("spawn");
		h.child.emit("exit", 17, null);
		await running;

		expect({ calls: h.calls, statuses: h.statuses }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "spawn:cli.exe:--serve", "terminate:17", "close"],
			statuses: [{ type: "ready" }, { type: "started" }, { type: "exit", code: 17, signal: null }],
		});
	});

	test("flushes the started status before terminating an immediately exiting CLI", async () => {
		const h = harness({ holdStarted: true });
		const running = runJobLauncher(h.control, h.api, h.start);
		await new Promise<void>((resolve) => setImmediate(resolve));
		h.child.emit("spawn");
		h.child.emit("exit", 0, null);
		await Promise.resolve();

		expect({ calls: h.calls, statuses: h.statuses.map(({ type }) => type) }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "spawn:cli.exe:--serve"],
			statuses: ["ready", "started"],
		});
		h.releaseStarted();
		await running;
		expect(h.calls.slice(-2)).toEqual(["terminate:0", "close"]);
		expect(h.statuses.at(-1)).toEqual({ type: "exit", code: 0, signal: null });
	});

	test("reports setup failure without starting the CLI", async () => {
		const h = harness({ fail: "assign" });
		await runJobLauncher(h.control, h.api, h.start);

		expect({ calls: h.calls, statuses: h.statuses.map(({ type }) => type) }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "close"],
			statuses: ["unavailable"],
		});
	});

	test("a closed control pipe terminates the job", async () => {
		const h = harness();
		const running = runJobLauncher(h.control, h.api, h.start);
		await new Promise<void>((resolve) => setImmediate(resolve));
		h.closes.at(-1)?.();
		await running;

		expect({ calls: h.calls, statuses: h.statuses }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "spawn:cli.exe:--serve", "terminate:1", "close"],
			statuses: [{ type: "ready" }],
		});
	});

	test("reports a child that could not be started", async () => {
		const h = harness({ fail: "spawn" });
		await runJobLauncher(h.control, h.api, h.start);

		expect({ calls: h.calls, statuses: h.statuses.map(({ type }) => type) }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "spawn:cli.exe:--serve", "terminate:1", "close"],
			statuses: ["ready", "failed"],
		});
	});

	test("reports an error before the child spawns", async () => {
		const h = harness();
		const running = runJobLauncher(h.control, h.api, h.start);
		await new Promise<void>((resolve) => setImmediate(resolve));
		h.child.emit("error", new Error("missing"));
		await running;

		expect({ calls: h.calls, statuses: h.statuses.map(({ type }) => type) }).toEqual({
			calls: ["create", "killOnClose", "assignSelf", "spawn:cli.exe:--serve", "terminate:1", "close"],
			statuses: ["ready", "failed"],
		});
	});
});
