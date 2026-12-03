# @nyaaai/ui

React settings page for providers, models and usage. The page and its host talk over a `Port`: `post(message)`, and `receive(listener)`, which answers its unsubscribe. The host stores everything. A host's own messages go through `send` on either end, to `PageClient`'s second argument or the router's `other`.

## Page

```tsx
import { PageClient, type Port } from "@nyaaai/ui/channel";
import { BrowseModels, type BrowserState, ModelBrowser } from "@nyaaai/ui/modelBrowser";
import { ModelPicks, ModelsTable, ZdrOnly } from "@nyaaai/ui/models";
import { type ProviderFiles, Providers } from "@nyaaai/ui/providers";
import { Notice, SettingsProvider } from "@nyaaai/ui/settings";
import { useState } from "react";
import { createRoot } from "react-dom/client";

function Page({ files }: { files: ProviderFiles }) {
	const [browser, setBrowser] = useState<BrowserState | null>(null);
	if (browser !== null) return <ModelBrowser state={browser} onChange={setBrowser} onBack={() => setBrowser(null)} />;
	return (
		<>
			<Notice />
			<Providers files={files} />
			<ModelPicks uses={[{ use: "chat", label: "Chat" }]} />
			<ZdrOnly />
			<ModelsTable />
			<BrowseModels onOpen={setBrowser} />
		</>
	);
}

export function openPage(root: Element, port: Port, files: ProviderFiles) {
	createRoot(root).render(<SettingsProvider client={new PageClient(port)}><Page files={files} /></SettingsProvider>);
}
```

## Host

`engine` is `composeEngine(deps)`, started. `storage` writes what `deps.list` and `deps.keys` read; both tell of each change. `pick` reads the stored chat model. When the page closes, call `unsubscribe()` and `router.dispose()`.

```ts
import * as ai from "@nyaaai/agentic/engine";
import { HostRouter, type Port } from "@nyaaai/ui/channel";

export function openHost(port: Port, engine: ai.Engine, deps: ai.EngineDeps, storage: ai.ProviderStorage, pick: () => ai.StoredPick) {
	const store = new ai.StoredProviders(storage);
	const edits = engine.providerEdits(store);
	let options: ai.ResolvedOption[] | null = null;
	let reads = 0;
	const show = () => {
		const entries = deps.list.entries();
		const providers = entries.map((entry) => ai.providerView(entry, engine.health.status(entry.id), ai.KINDS));
		const uses = options && [{ use: ai.CHAT, options, stored: pick() }];
		const held = { entries, stored: deps.registry.stored(), zdrOnly: deps.zdrOnly(), test: null };
		router.show(ai.settingsSnapshot({ providers, kinds: ai.kindLines(ai.KINDS), uses, ...held }));
	};
	const refresh = async () => {
		const read = ++reads;
		show();
		const rows = await engine.resolver.rows(ai.CHAT);
		if (read === reads) options = rows;
		show();
	};
	const router = new HostRouter(port, {
		handlers: {
			addProvider: ({ fields }, signal) =>
				edits.add(fields, signal).then((added) => (typeof added === "string" ? added : null)),
			removeProvider: ({ entry }) => edits.remove(entry),
		},
		opened: () => {
			for (const { id } of deps.list.entries()) engine.health.check(id);
			void refresh();
		},
		incompatible: (version) => console.error(`The page has contract ${version}.`),
		failed: console.error,
	});
	const unsubscribe = engine.onRoutesChanged(() => void refresh());
	return { router, refresh, unsubscribe };
}
```

## Requests

A handler gets the request and an `AbortSignal`. It answers null once saved, a read's value, or a `RefusalCode`. Without a handler, the page shows an error. `entry` is a provider's id, `model` a row key. The model edits (`editPick` to `editZdrOnly`) answer a `ModelChange` to write, or a refusal. Call `refresh` after a write.

| Type | Gets | Handler |
| --- | --- | --- |
| `addProvider` | `fields` | `edits.add`, as above |
| `editUrl`, `editKey` | `entry`, `url` or `secret` | `edits.editUrl`, `edits.editKey` |
| `extraUsage` | `entry`, `on` | `edits.extraUsage` |
| `removeProvider`, `reorderProviders` | `entry`, or `entries` in order | `edits.remove`, `edits.reorder` |
| `balance` | `entry` | Opens `KINDS[kind].balance` |
| `exportProviders` | | Answers `{ file }`, from `exportProviders` |
| `importProviders` | `file` | `store.apply({ plan: (stored) => importProviders(stored, file, deps.ids) }, signal)` |
| `browse` | `entry?`, none: the first that lists models | Answers `{ entry, models }`, from `KINDS[kind].browse(entry, engine.resolver.route(entry), deps.kindDeps(kind)).list(true)` |
| `detail` | `entry`, `model` | Answers `{ detail }`, from one `ModelDetails` |
| `usage` | `ask` | Answers `{ usage }`, from `usageView` |
| `pick`, `effort` | `use`, `model` or `effort` | `editPick`, `editEffort` |
| `addModel`, `removeModel` | `entry`, `model` | `addModel`, `removeModel` |
| `showModel`, `zdrOnly` | `model`, `shown`; or `on` | `editShown`, `editZdrOnly` |
| `test`, `cancelTest`, `clearTest` | `entry`, `model`; or nothing | Below |

## Test and Add

The host runs the test. The kind's `tester` gives it the model's facts. With no tester, answer `test` with `untestable`.

1. `test`: refuse with `testRunning`, `testRefusal(...)` or `reachRefusal(...)`. Else start, and answer null.
2. While it runs, show a `test` with its `checks`, `current` and `spent`, and no `outcome`.
3. At the end, write the result with `registry.record(...)`; `planRecord` adds a passed model. Then show the `outcome`: `tested`, `cancelled`, `unavailable`, `refused`, or `error` with an optional `reason`.
4. `cancelTest` aborts it. `clearTest` removes it: `test: null`.

## Components

| Component | Props |
| --- | --- |
| `SettingsProvider`, around the rest | `client` |
| `Notice` (why an edit was refused), `ModelsTable` | |
| `Providers` | `files`: `save(text)`, and `open()` for the text or null. `children?` follow the list |
| `FirstProvider`, the add form alone | `onChecking?(checking)` |
| `ModelPicks` | `uses`: `{ use, label }` each |
| `ZdrOnly` | `labelled?`: the text is the row's label |
| `BrowseModels` | `onOpen(state)` |
| `ModelBrowser`, with its own `Notice` | `state`, `onChange(state)`, `onBack()` |
| `Usage` | `saved`: the last `ask` or null. `onChange(ask)` |
| `parts`, for a host's own sections | `Title`, `Section`, `Row`, `ActionButton` and more |

## Styling

- `@nyaaai/ui/settings.css`, with these set on any ancestor, each prefixed `--ui-`: `text`, `dim`, `font`, `font-size`, `background`, `panel`, `accent`, `link`, `link-hover`, `hover`, `active`, `active-text`, `icon-hover`, `button`, `button-text`, `button-hover`, `select`, `select-text`, `input`, `input-text`.
- Optional: `mono`, `border`, `ok`, `warn`, `bad`, `progress`, `placeholder`, `icon`, `button-border`, `select-border`, `input-border`, `title-gap`, `label-width`.
- Icons: the stylesheet and font of `@vscode/codicons`. React: `react` and `react-dom` 19.3.0, one copy of each.
