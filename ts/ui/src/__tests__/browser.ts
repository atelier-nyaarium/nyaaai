// Runs a page in headless Chromium, its host in the test.

import { afterAll, test } from "bun:test";
import { readFileSync } from "node:fs";
import path from "node:path";
import type { SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { chromium, type Page } from "playwright-core";
import { type Handler, type Handlers, HostRouter, type PageRequest, type RequestType } from "../channel";

////////////////////////////////
//  Interfaces & Types

export interface OpenPage {
	page: Page;
	/** By request type. A type with none is saved. */
	answers: Handlers;
	/** Every request so far, waiting for `count` of them. */
	asked(count: number): Promise<unknown[]>;
	show(snapshot: SettingsSnapshot): void;
	/** What the page's `tell` gave. */
	told: unknown[];
}

////////////////////////////////
//  Constants

const SOURCES = path.join(import.meta.dirname, "..");

const WAIT_MS = 5_000;

////////////////////////////////
//  Functions & Helpers

async function bundle(entry: string): Promise<string> {
	const built = await Bun.build({
		entrypoints: [path.join(import.meta.dirname, entry)],
		target: "browser",
		define: { "process.env.NODE_ENV": '"production"' },
	});
	return (built.outputs[0] as Blob).text();
}

/** `entry` mounts the page. Its tests skip where no browser is installed. */
export async function pageTests(entry: string) {
	const browser = await chromium.launch().catch((error: Error) => {
		if (error.message.includes("Executable doesn't exist")) return null;
		throw error;
	});
	const script = browser === null ? "" : await bundle(entry);
	const style = readFileSync(path.join(SOURCES, "settings.css"), "utf8");
	afterAll(() => browser?.close());

	const open = async (first: SettingsSnapshot, given: Handlers = {}): Promise<OpenPage> => {
		if (browser === null) throw new Error("no browser");
		const page = await browser.newPage({ viewport: { width: 960, height: 800 } });
		let snapshot = first;
		const answers: Handlers = { ...given };
		const requests: unknown[] = [];
		const told: unknown[] = [];
		const answer = (request: PageRequest, signal: AbortSignal) => {
			const { id, ...asked } = request;
			requests.push(asked);
			const held = answers[request.type] as Handler<RequestType> | undefined;
			return held === undefined ? null : held(request, signal);
		};
		let take: (message: unknown) => void = () => {};
		const router = new HostRouter(
			{
				post: (message) => void page.evaluate((each) => window.toPage(each), message),
				receive: (listener) => {
					take = listener;
					return () => {};
				},
			},
			{
				handlers: new Proxy({}, { get: () => answer }),
				opened: () => router.show(snapshot),
				incompatible: () => {},
				failed: () => {},
				other: (message) => {
					const { type: _type, ...held } = message as { type: string };
					told.push(held);
				},
			},
		);
		await page.exposeFunction("toHost", (message: unknown) => take(message));
		await page.setContent(`<!DOCTYPE html><style>${style}</style>`);
		await page.addScriptTag({ content: script });
		return {
			page,
			answers,
			told,
			asked: async (count) => {
				const end = Date.now() + WAIT_MS;
				while (requests.length < count && Date.now() < end) await Bun.sleep(5);
				return requests;
			},
			show: (next) => {
				snapshot = next;
				router.show(next);
			},
		};
	};
	return { open, test: test.skipIf(browser === null) };
}
