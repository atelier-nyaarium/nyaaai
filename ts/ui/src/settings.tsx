// A settings page: its client, its snapshot and its notice line.

import { type RefusalAbout, refusalText } from "@nyaaai/agentic/settings/text";
import type { SettingsSnapshot } from "@nyaaai/contract/shapes/settings";
import { createContext, type ReactNode, useContext, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import type { Answer, Outcome, PageAsk, PageClient } from "./channel";
import { Refusal } from "./parts";

////////////////////////////////
//  Interfaces & Types

export interface Settings {
	client: PageClient;
	snapshot: SettingsSnapshot;
	/** Why the last `edit` was not done. */
	notice: string | null;
	/** Asks, with a refusal on the notice line. True once saved. */
	edit(ask: PageAsk, about?: RefusalAbout): Promise<boolean>;
}

////////////////////////////////
//  Constants

const Context = createContext<Settings | null>(null);

////////////////////////////////
//  Functions & Helpers

export function useSettings(): Settings {
	const settings = useContext(Context);
	if (settings === null) throw new Error("no SettingsProvider");
	return settings;
}

/** Null once done, or when a newer request replaced it. */
export function refusalOf(outcome: Outcome<unknown>, about?: RefusalAbout): string | null {
	if (outcome.kind === "refused") return refusalText(outcome.code, about);
	if (outcome.kind === "done" || outcome.code === "superseded") return null;
	return "Error saving";
}

/** A control's value while its edit is saved. A newer `held` replaces it; `restore` goes back. */
export function useShown<T>(held: T): [shown: T, show: (next: T) => void, restore: () => void] {
	const [state, setState] = useState({ held, shown: held });
	if (!Object.is(state.held, held)) setState({ held, shown: held });
	return [
		state.shown,
		(shown) => setState((current) => ({ ...current, shown })),
		() => setState((current) => ({ ...current, shown: current.held })),
	];
}

/** Asks again when `ask` changes. Undefined while it loads, or with `keep` the last outcome. */
export function useRead<A extends PageAsk>(ask: A, keep = false) {
	const { client } = useSettings();
	const [tries, setTries] = useState(0);
	const [held, setHeld] = useState<{ key: string; outcome: Outcome<Answer<A["type"]>> } | null>(null);
	const asked = JSON.stringify(ask);
	// A retry never keeps.
	const key = keep ? `${tries}` : `${tries} ${asked}`;
	useEffect(() => {
		const abort = new AbortController();
		void client.ask(JSON.parse(asked) as A, abort.signal).then((outcome) => {
			if (!abort.signal.aborted) setHeld({ key, outcome });
		});
		return () => abort.abort();
	}, [client, asked, key]);
	return { outcome: held?.key === key ? held.outcome : undefined, retry: () => setTries((count) => count + 1) };
}

////////////////////////////////
//  Components

/** The page's root element. Blank until the first snapshot. */
export function SettingsProvider({ client, children }: { client: PageClient; children: ReactNode }) {
	const state = useSyncExternalStore(client.subscribe, client.state);
	const [notice, setNotice] = useState<string | null>(null);
	const snapshot = state.kind === "ready" ? state.snapshot : null;
	const settings = useMemo((): Settings | null => {
		if (snapshot === null) return null;
		const edit = async (ask: PageAsk, about?: RefusalAbout) => {
			const outcome = await client.ask(ask);
			setNotice(refusalOf(outcome, about));
			return outcome.kind === "done";
		};
		return { client, snapshot, notice, edit };
	}, [client, snapshot, notice]);
	if (state.kind === "waiting") return null;
	const shown = settings === null ? "Page out of date. Reload." : <Context value={settings}>{children}</Context>;
	return <div className="ui-settings">{shown}</div>;
}

/** Where `edit` shows a refusal. */
export function Notice() {
	const { notice } = useSettings();
	return notice === null ? null : (
		<div className="notice">
			<Refusal text={notice} />
		</div>
	);
}
