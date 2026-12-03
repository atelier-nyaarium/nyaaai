// A test page's end of the port. Runs in the browser.

import type { ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { PageClient } from "../channel";
import { SettingsProvider } from "../settings";

declare global {
	interface Window {
		/** To the test. */
		toHost(message: unknown): void;
		/** From the test. */
		toPage(message: unknown): void;
	}
}

/** `tell` gives the test what a host's callback was given. */
export function mount(screen: (tell: (told: object) => void) => ReactNode): void {
	const client = new PageClient({
		post: (message) => window.toHost(message),
		receive: (listener) => {
			window.toPage = listener;
			return () => {};
		},
	});
	const root = document.createElement("div");
	document.body.append(root);
	const tell = (told: object) => client.send({ type: "told", ...told });
	createRoot(root).render(<SettingsProvider client={client}>{screen(tell)}</SettingsProvider>);
}
