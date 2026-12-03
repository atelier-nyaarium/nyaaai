import { expect, test } from "bun:test";
import { CHAT, type Engine, MODELS, type ResolvedOption } from "@nyaaai/agentic/engine";
import { unknownView } from "@nyaaai/agentic/models/view";
import { PageClient, type Port } from "../channel";
import { openSettingsHost, type SettingsHostDeps, type StoredSettings } from "../host";

////////////////////////////////
//  Helpers

const OPTIONS = MODELS.slice(0, 2).map((row) => ({
	key: row.key,
	view: unknownView(row),
	via: { entry: "main", label: "Main" },
}));

const STORED: StoredSettings = {
	entries: [],
	registry: { tested: {}, added: {}, hidden: [] },
	picks: [{ use: CHAT, stored: { key: "" } }],
	zdrOnly: false,
};

const ENGINE = {
	entries: { incarnations: () => [] },
	health: { checkUnread: () => {} },
	kinds: {},
	resolver: {},
	providerEdits: () => ({}),
	onRoutesChanged: () => () => {},
} as unknown as Engine;

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function ends(): [Port, Port] {
	const heard: [Set<(message: unknown) => void>, Set<(message: unknown) => void>] = [new Set(), new Set()];
	const end = (own: 0 | 1, far: 0 | 1): Port => ({
		post: (message) => {
			for (const listener of heard[far]) listener(message);
		},
		receive: (listener) => {
			heard[own].add(listener);
			return () => heard[own].delete(listener);
		},
	});
	return [end(0, 1), end(1, 0)];
}

/** Each read of the options waits for the test. */
function opened() {
	const reads: ((options: readonly ResolvedOption[]) => void)[] = [];
	const [host, page] = ends();
	const { refresh } = openSettingsHost(host, {
		engine: ENGINE,
		store: {} as SettingsHostDeps["store"],
		stored: () => STORED,
		change: async () => null,
		usage: async () => [],
		openUrl: () => {},
		failed: () => {},
		options: () => new Promise((resolve) => reads.push(resolve)),
	});
	return { client: new PageClient(page), refresh, reads };
}

////////////////////////////////
//  Tests

test("a late read of the options never replaces a newer one", async () => {
	const { client, refresh, reads } = opened();
	refresh();
	reads[1]?.(OPTIONS.slice(1));
	await settle();
	reads[0]?.(OPTIONS);
	await settle();
	const state = client.state();
	const uses = state.kind === "ready" ? state.snapshot.models?.uses : undefined;
	expect(uses?.[0]?.options.map(({ key }) => key)).toEqual(OPTIONS.slice(1).map(({ key }) => key));
});
