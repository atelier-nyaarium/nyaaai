# @nyaaai/ui

React settings page for providers, models and usage. The page and its host talk over a `Port`: `post(message)`, and `receive(listener)`, which answers its unsubscribe. The host stores everything.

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

`engine` is `composeEngine(deps)`, started. `providers` writes what `deps.list` and `deps.keys` read; both tell of each change. Open one host per page, and `dispose()` it when the page closes.

```ts
import { type Engine, type ModelChange, type ProviderStorage, StoredProviders } from "@nyaaai/agentic/engine";
import type { Port } from "@nyaaai/ui/channel";
import { openSettingsHost, type SettingsHostDeps, type StoredSettings } from "@nyaaai/ui/host";

export function settingsHosts(
	engine: Engine,
	providers: ProviderStorage,
	settings: { read(): StoredSettings; write(change: ModelChange): Promise<void> },
	rest: Pick<SettingsHostDeps, "usage" | "openUrl" | "failed">,
) {
	const store = new StoredProviders(providers);
	let tail: Promise<unknown> = Promise.resolve();
	const change: SettingsHostDeps["change"] = (plan) => {
		const turn = tail.then(async () => {
			const planned = await plan(settings.read());
			if (typeof planned === "string") return planned;
			await settings.write(planned);
			return null;
		});
		tail = turn.catch(() => {});
		return turn;
	};
	return (port: Port) => openSettingsHost(port, { engine, store, stored: settings.read, change, ...rest });
}
```

| Port | |
| --- | --- |
| `usage()` | The usage records, newest first |
| `openUrl(url)` | Opens a provider's balance page |
| `failed(type, error)` | Logs what the page is not told |
| `options?(use)` | A use's rows, if the host caches them |
| `own?()`, `other?(message)` | The host's own messages: one before each snapshot, and those from the page. `PageClient` takes `send` and a listener |
| `tester?` | Below |

Call `refresh()` when a pick or the zero-retention switch changes elsewhere, `show()` when `own()` or the test does.

## Test and Add

`tester` runs the test, with the model's facts from the kind's `tester`. Without one, no model can be tested.

1. `test`: refuse with `testRunning`, `testRefusal(...)` or `reachRefusal(...)`. Else start, and answer null.
2. `shown()` answers the test with its `checks`, `current` and `spent`, and no `outcome` while it runs.
3. At the end, write the result with `registry.record(...)`; `planRecord` adds a passed model. Then set the `outcome`: `tested`, `cancelled`, `unavailable`, `refused`, or `error` with an optional `reason`.
4. `cancelTest` aborts it. After `clearTest`, `shown()` answers null.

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
