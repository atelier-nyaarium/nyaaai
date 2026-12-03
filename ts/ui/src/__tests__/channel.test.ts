import { expect, test } from "bun:test";
import { CONTRACT_VERSION } from "@nyaaai/contract/shape";
import type { SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { type Handlers, HostRouter, PageClient, type Port } from "../channel";

////////////////////////////////
//  Helpers

const SNAPSHOT: SettingsSnapshot = {
	providers: [],
	kinds: [],
	models: null,
	records: {},
	zdrOnly: true,
	test: null,
};

const ASK = { feature: "chat", model: null, entry: null, failures: false };

const usageOf = (feature: string) => ({ usage: { features: [], feature, rows: [], open: null } });

/** One end, and what arrives at the other. */
function fakeEnd() {
	const listeners = new Set<(message: unknown) => void>();
	const posted: unknown[] = [];
	const port: Port = {
		post: (message) => posted.push(message),
		receive: (listener) => {
			listeners.add(listener);
			return () => listeners.delete(listener);
		},
	};
	const give = (message: unknown) => {
		for (const listener of [...listeners]) listener(message);
	};
	return { port, posted, give };
}

/** Both ends; a message arrives as a copy, at once. */
function joined() {
	const page = fakeEnd();
	const host = fakeEnd();
	const link = (from: typeof page, to: typeof page): Port => ({
		...from.port,
		post: (message) => {
			from.posted.push(message);
			to.give(structuredClone(message));
		},
	});
	return { page: { ...page, port: link(page, host) }, host: { ...host, port: link(host, page) } };
}

function opened(handlers: Handlers = {}) {
	const ends = joined();
	const pageOwn: unknown[] = [];
	const hostOwn: unknown[] = [];
	const failures: string[] = [];
	const router = new HostRouter(ends.host.port, {
		handlers,
		opened: () => router.show(SNAPSHOT),
		incompatible: () => {},
		failed: (type) => failures.push(type),
		other: (message) => hostOwn.push(message),
	});
	const client = new PageClient(ends.page.port, (message) => pageOwn.push(message));
	return { ...ends, router, client, pageOwn, hostOwn, failures };
}

////////////////////////////////
//  Tests

test("a page that opens gets a snapshot, and each newer one", () => {
	const { client, router } = opened();
	let changes = 0;
	const off = client.subscribe(() => changes++);
	expect(client.state()).toEqual({ kind: "ready", snapshot: SNAPSHOT });
	router.show({ ...SNAPSHOT, zdrOnly: false });
	expect(client.state()).toEqual({ kind: "ready", snapshot: { ...SNAPSHOT, zdrOnly: false } });
	off();
	router.show(SNAPSHOT);
	expect(changes).toBe(1);
});

test("every request is answered by its id", async () => {
	const { client, failures } = opened({
		pick: () => null,
		effort: () => "noEffort",
		zdrOnly: () => {
			throw new Error("private detail");
		},
		detail: async (request) => ({ detail: { efforts: [request.model] } }),
	});
	const answers = await Promise.all([
		client.ask({ type: "pick", use: "chat", model: "model-a" }),
		client.ask({ type: "effort", use: "chat", effort: "low" }),
		client.ask({ type: "zdrOnly", on: true }),
		client.ask({ type: "detail", entry: "e1", model: "model-a" }),
		client.ask({ type: "balance", entry: "e1" }),
	]);
	expect(answers).toEqual([
		{ kind: "done", value: null },
		{ kind: "refused", code: "noEffort" },
		{ kind: "failed", code: "error" },
		{ kind: "done", value: { detail: { efforts: ["model-a"] } } },
		{ kind: "failed", code: "unsupported" },
	]);
	expect(failures).toEqual(["zdrOnly"]);
});

test("a newer read supersedes the older one of its type only", async () => {
	const held: Array<() => void> = [];
	const signals: AbortSignal[] = [];
	const { client, host } = opened({
		usage: ({ ask }, signal) => {
			signals.push(signal);
			return new Promise((resolve) => held.push(() => resolve(usageOf(ask.feature))));
		},
		browse: async () => ({ entry: "e1", models: [] }),
		pick: async () => null,
	});
	const older = client.ask({ type: "usage", ask: ASK });
	const browsed = client.ask({ type: "browse" });
	const edits = [1, 2].map(() => client.ask({ type: "pick", use: "chat", model: "model-a" }));
	const newer = client.ask({ type: "usage", ask: { ...ASK, feature: "wand" } });
	expect(await older).toEqual({ kind: "failed", code: "superseded" });
	expect(signals.map(({ aborted }) => aborted)).toEqual([true, false]);
	for (const release of held) release();
	expect(await newer).toEqual({ kind: "done", value: usageOf("wand") });
	expect((await browsed).kind).toBe("done");
	expect((await Promise.all(edits)).map(({ kind }) => kind)).toEqual(["done", "done"]);
	expect(host.posted.filter((message) => (message as { type: string }).type === "usage")).toHaveLength(1);
});

test("a late answer to a superseded read is dropped", async () => {
	const { port, posted, give } = fakeEnd();
	const client = new PageClient(port);
	give({ type: "hello", version: CONTRACT_VERSION });
	void client.ask({ type: "usage", ask: ASK });
	const newer = client.ask({ type: "usage", ask: ASK });
	const [older, latest] = posted.slice(1).map((message) => (message as { id: string }).id);
	give({ type: "usage", id: older, ...usageOf("chat") });
	give({ type: "usage", id: latest, ...usageOf("wand") });
	expect(await newer).toEqual({ kind: "done", value: usageOf("wand") });
});

test("a cancel that comes too late is answered as saved", async () => {
	const untilAborted = (signal: AbortSignal) =>
		new Promise<void>((resolve) => signal.addEventListener("abort", () => resolve()));
	const { client } = opened({
		addProvider: async (_request, signal) => {
			await untilAborted(signal);
			throw signal.reason;
		},
		editKey: async (_request, signal) => {
			await untilAborted(signal);
			return null;
		},
	});
	const abort = new AbortController();
	const added = client.ask({ type: "addProvider", fields: { kind: "openrouter", label: "" } }, abort.signal);
	const edited = client.ask({ type: "editKey", entry: "e1", secret: "made-up" }, abort.signal);
	abort.abort();
	expect(await added).toEqual({ kind: "failed", code: "cancelled" });
	expect(await edited).toEqual({ kind: "done", value: null });
});

test("another version: each side is told, and neither acts", async () => {
	const host = fakeEnd();
	const told: string[] = [];
	const router = new HostRouter(host.port, {
		handlers: {
			pick: () => {
				told.push("pick");
				return null;
			},
		},
		opened: () => told.push("opened"),
		incompatible: (version) => told.push(version),
		failed: () => {},
		other: () => told.push("other"),
	});
	host.give({ type: "hello", version: "99.0.0" });
	host.give({ type: "pick", id: "1", use: "chat", model: "model-a" });
	host.give({ type: "own" });
	router.show(SNAPSHOT);
	router.send({ type: "own" });
	expect(told).toEqual(["99.0.0"]);
	expect(host.posted).toEqual([{ type: "hello", version: CONTRACT_VERSION }]);

	const page = fakeEnd();
	const client = new PageClient(page.port, () => told.push("own"));
	const asked = client.ask({ type: "balance", entry: "e1" });
	page.give({ type: "hello", version: "99.0.0" });
	page.give({ type: "snapshot", snapshot: SNAPSHOT });
	page.give({ type: "own" });
	expect(client.state()).toEqual({ kind: "incompatible", version: "99.0.0" });
	expect(await asked).toEqual({ kind: "failed", code: "incompatible" });
	expect(await client.ask({ type: "balance", entry: "e1" })).toEqual({ kind: "failed", code: "incompatible" });
	client.send({ type: "own" });
	expect(page.posted).toHaveLength(2);
	expect(told).toEqual(["99.0.0"]);
});

test("a message neither side knows goes to the host's own listener", () => {
	const { client, router, pageOwn, hostOwn } = opened();
	client.send({ type: "showLog" });
	router.send({ type: "notice" });
	expect(hostOwn).toEqual([{ type: "showLog" }]);
	expect(pageOwn).toEqual([{ type: "notice" }]);
});

test("a malformed shared message never reaches the host's own listener", () => {
	const { page, host, hostOwn } = opened({ editKey: () => null });
	host.give({ type: "editKey", id: "7", secret: "made-up" });
	host.give({ type: "editKey", secret: "made-up" });
	expect(hostOwn).toEqual([]);
	expect(host.posted.slice(2)).toEqual([{ type: "failed", id: "7", code: "malformed" }]);
	expect(page.posted).toHaveLength(1);
});

test("only a shared message's own fields cross", async () => {
	const leaky = { ...SNAPSHOT, secret: "made-up" };
	const { client, router, host } = opened({ detail: async () => ({ detail: {}, secret: "made-up" }) });
	router.show(leaky);
	await client.ask({ type: "detail", entry: "e1", model: "model-a" });
	expect(JSON.stringify(host.posted)).not.toContain("made-up");
});

test("a page that reloads is not given the old page's answers", async () => {
	const held: Array<() => void> = [];
	const { client, page, host } = opened({
		browse: () => new Promise((resolve) => held.push(() => resolve({ entry: `e${held.length}`, models: [] }))),
	});
	void client.ask({ type: "browse" });
	client.dispose();
	const reloaded = new PageClient(page.port);
	const browsed = reloaded.ask({ type: "browse" });
	held[0]?.();
	await Promise.resolve();
	expect(host.posted.some((message) => (message as { type: string }).type === "browse")).toBe(false);
	held[1]?.();
	expect((await browsed).kind).toBe("done");
});

test("a closed page's requests end", async () => {
	const { client } = opened({ browse: () => new Promise(() => {}) });
	const browsed = client.ask({ type: "browse" });
	client.dispose();
	expect(await browsed).toEqual({ kind: "failed", code: "closed" });
	expect(await client.ask({ type: "browse" })).toEqual({ kind: "failed", code: "closed" });
});
