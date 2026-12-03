// The provider list, and a first provider's form.

import { addDraft, addState, providerRow, type RowAction } from "@nyaaai/agentic/settings/providerRows";
import type { KindLine, ProviderView } from "@nyaaai/contract/shapes/provider";
import { trimText } from "@nyaaai/contract/text";
import {
	type DOMAttributes,
	type DragEvent,
	type FormEvent,
	type KeyboardEvent,
	type ReactNode,
	type Ref,
	useEffect,
	useRef,
	useState,
} from "react";
import type { Outcome } from "./channel";
import { ActionButton, Checkbox, LinkButton, Refusal, Row, Section, Status } from "./parts";
import { refusalOf, useSettings, useShown } from "./settings";

////////////////////////////////
//  Interfaces & Types

/** Choosing a file is the host's. */
export interface ProviderFiles {
	save(text: string): void;
	/** Null when none was chosen. */
	open(): Promise<string | null>;
}

/** What a row's links open in its place. */
type Opened = "editUrl" | "editKey" | "remove";

type Adding = { kind: "checking" } | { kind: "refused"; outcome: Outcome<unknown> } | { kind: "added" } | null;

type Drop = Pick<DOMAttributes<HTMLElement>, "onDragOver" | "onDrop">;

type Drag = Drop & Pick<DOMAttributes<HTMLElement>, "onDragStart" | "onDragEnd">;

////////////////////////////////
//  Constants

/** Kind headings by field. */
const GROUPS: ReadonlyArray<[KindLine["field"], string]> = [
	["key", "Hosted"],
	["url", "Local"],
];

const LINKS: ReadonlyArray<[Opened & RowAction, string]> = [
	["editUrl", "Edit URL"],
	["editKey", "Edit key"],
	["remove", "Remove"],
];

const BLANK = { label: "", value: "", key: "", checking: false };

////////////////////////////////
//  Functions & Helpers

function onEscape(action: () => void): (event: KeyboardEvent) => void {
	return (event) => {
		if (event.key === "Escape") action();
	};
}

/** A ref that focuses on mount. */
function takeFocus(element: HTMLElement | null): void {
	element?.focus();
}

/** An order a person drags. */
function useOrder(ids: readonly string[], save: (order: string[]) => Promise<boolean>) {
	const listed = ids.join("\n");
	const [shown, show, restore] = useShown(listed);
	const [dragged, setDragged] = useState<string | null>(null);
	// Drag events outrun renders.
	const live = useRef(shown);
	live.current = shown;
	const order = () => live.current.split("\n");
	const move = (next: string[]) => {
		const joined = next.join("\n");
		if (joined === live.current) return;
		live.current = joined;
		show(joined);
	};
	const onDrop = (event: DragEvent) => {
		if (dragged === null) return;
		event.preventDefault();
		setDragged(null);
		if (live.current === listed) return;
		void save(order()).then((saved) => {
			if (!saved) restore();
		});
	};
	const last: Drop = {
		onDragOver: (event) => {
			if (dragged === null) return;
			event.preventDefault();
			move([...order().filter((id) => id !== dragged), dragged]);
		},
		onDrop,
	};
	const row = (id: string): Drag => ({
		onDragStart: (event) => {
			setDragged(id);
			event.dataTransfer.effectAllowed = "move";
			event.dataTransfer.setData("text/plain", id);
		},
		onDragOver: (event) => {
			if (dragged === null) return;
			event.preventDefault();
			if (dragged === id) return;
			const box = event.currentTarget.getBoundingClientRect();
			const next = order().filter((each) => each !== dragged);
			next.splice(next.indexOf(id) + (event.clientY > box.top + box.height / 2 ? 1 : 0), 0, dragged);
			move(next);
		},
		onDrop,
		onDragEnd: () => {
			// Dropped outside the list.
			if (dragged === null) return;
			setDragged(null);
			restore();
		},
	});
	return { order: shown.split("\n"), moving: shown === listed ? null : dragged, row, last };
}

////////////////////////////////
//  Components

/** No state holds its text. */
function KeyField(props: {
	ref?: Ref<HTMLInputElement>;
	name?: string;
	placeholder: string;
	readOnly?: boolean;
	onChange: () => void;
}) {
	return (
		<input
			type="password"
			className="text field secret"
			aria-label="API key"
			ref={props.ref}
			name={props.name}
			placeholder={props.placeholder}
			autoComplete="off"
			spellCheck={false}
			readOnly={props.readOnly}
			onChange={props.onChange}
		/>
	);
}

/** Ends at a saved value or a cancel. */
function EditField({ provider, field, onClose }: { provider: ProviderView; field: "url" | "key"; onClose(): void }) {
	const { client } = useSettings();
	const input = useRef<HTMLInputElement>(null);
	const asking = useRef<AbortController | null>(null);
	const [filled, setFilled] = useState(field === "url" && provider.url !== undefined);
	const [checking, setChecking] = useState(false);
	const [refusal, setRefusal] = useState<string | null>(null);
	useEffect(() => {
		input.current?.focus();
		return () => asking.current?.abort();
	}, []);
	const typed = () => {
		setFilled(trimText(input.current?.value ?? "") !== "");
		setRefusal(null);
	};
	const save = async (event: FormEvent) => {
		event.preventDefault();
		if (input.current === null || checking) return;
		const text = trimText(input.current.value);
		if (text === "") return;
		if (field === "key") {
			input.current.value = "";
			setFilled(false);
		}
		input.current.focus();
		setRefusal(null);
		setChecking(true);
		const abort = new AbortController();
		asking.current = abort;
		const { id: entry, label } = provider;
		const outcome = await client.ask(
			field === "url" ? { type: "editUrl", entry, url: text } : { type: "editKey", entry, secret: text },
			abort.signal,
		);
		if (abort.signal.aborted) return;
		setChecking(false);
		if (outcome.kind === "done") onClose();
		else setRefusal(refusalOf(outcome, { provider: label, field }));
	};
	return (
		<form className="edit" onSubmit={save} onKeyDown={onEscape(onClose)}>
			<span className="state">
				{field === "url" ? (
					<input
						type="text"
						className="text field"
						aria-label="URL"
						ref={input}
						placeholder="URL"
						spellCheck={false}
						defaultValue={provider.url}
						readOnly={checking}
						onChange={typed}
					/>
				) : (
					<KeyField ref={input} placeholder="API key" readOnly={checking} onChange={typed} />
				)}
				{checking ? <Status state={addState({ kind: "checking" })} /> : null}
				<Refusal text={refusal} />
			</span>
			<span className="actions">
				<ActionButton disabled={checking || !filled}>Save</ActionButton>
				<LinkButton onClick={onClose}>Cancel</LinkButton>
			</span>
		</form>
	);
}

function ProviderLine(props: {
	provider: ProviderView;
	moving: boolean;
	drag: Drag;
	opened: Opened | null;
	onOpen(opened: Opened | null): void;
}) {
	const { provider, opened, onOpen } = props;
	const { client, snapshot, edit } = useSettings();
	const row = providerRow(provider, snapshot.kinds);
	const [extra, showExtra, restoreExtra] = useShown(row.extraUsage);
	const [removing, setRemoving] = useState(false);
	const [refusal, setRefusal] = useState<string | null>(null);
	const line = useRef<HTMLDivElement>(null);
	// The link that takes focus back.
	const returning = useRef<Opened | null>(null);
	const { id: entry, label } = provider;

	const close = () => {
		const focused = document.activeElement;
		if (focused === document.body || line.current?.contains(focused)) returning.current = opened;
		onOpen(null);
	};
	const open = (act: Opened) => {
		setRefusal(null);
		onOpen(act);
	};
	const remove = async (event: FormEvent) => {
		event.preventDefault();
		setRemoving(true);
		setRefusal(null);
		const outcome = await client.ask({ type: "removeProvider", entry });
		setRemoving(false);
		if (outcome.kind === "done") onOpen(null);
		else setRefusal(refusalOf(outcome, { provider: label }));
	};
	const allowExtra = async (on: boolean) => {
		showExtra(on);
		if (!(await edit({ type: "extraUsage", entry, on }, { provider: label }))) restoreExtra();
	};
	const focusReturned = (act: Opened) => (link: HTMLButtonElement | null) => {
		if (link === null || returning.current !== act) return;
		returning.current = null;
		link.focus();
	};

	return (
		<div
			className={props.moving ? "provider dragging" : "provider"}
			ref={line}
			draggable={opened === null}
			{...props.drag}
		>
			<span className="grip codicon codicon-gripper" />
			<span className="kind">{row.kindLabel}</span>
			<span className="name">{row.label}</span>
			{opened === "editUrl" || opened === "editKey" ? (
				<EditField
					// A typed key is for one address.
					key={opened === "editKey" ? `${provider.kind} ${provider.url}` : opened}
					provider={provider}
					field={opened === "editUrl" ? "url" : "key"}
					onClose={close}
				/>
			) : (
				<>
					<span className="state">
						<Status state={row.state} />
						{row.facts === undefined ? null : <span className="dim facts">{row.facts}</span>}
						{row.actions.includes("extraUsage") ? (
							<Checkbox label="Allow extra usage" checked={extra === true} onChange={allowExtra} />
						) : null}
						{row.actions.includes("balance") ? (
							<LinkButton onClick={() => void edit({ type: "balance", entry }, { provider: label })}>
								Balance <span className="codicon codicon-link-external" />
							</LinkButton>
						) : null}
						<Refusal text={opened === "remove" ? refusal : null} />
					</span>
					{opened === "remove" ? (
						<form className="actions" onSubmit={remove} onKeyDown={onEscape(close)}>
							<ActionButton disabled={removing}>Remove</ActionButton>
							<LinkButton ref={takeFocus} onClick={close}>
								Cancel
							</LinkButton>
						</form>
					) : (
						<span className="actions">
							{LINKS.map(([act, text]) =>
								row.actions.includes(act) ? (
									<LinkButton key={act} ref={focusReturned(act)} onClick={() => open(act)}>
										{text}
									</LinkButton>
								) : null,
							)}
						</span>
					)}
				</>
			)}
		</div>
	);
}

/** A sent key or URL leaves its field. */
function AddForm(props: {
	className: string;
	/** Leaves the first grid cell empty. */
	spacer?: boolean;
	drop?: Drop;
	/** Shown once added; else the label is cleared. */
	added?: ReactNode;
	onChecking?: ((checking: boolean) => void) | undefined;
}) {
	const { client, snapshot } = useSettings();
	const { kinds } = snapshot;
	const form = useRef<HTMLFormElement>(null);
	const [picked, setPicked] = useState(0);
	const [filled, setFilled] = useState(false);
	const [adding, setAdding] = useState<Adding>(null);
	const line = kinds[picked] ?? kinds[0];
	if (line === undefined) return null;

	const input = (name: string) => form.current?.elements.namedItem(name) as HTMLInputElement | null;
	const textOf = (name: string) => input(name)?.value ?? "";
	const clear = (...names: string[]) => {
		for (const held of names.map(input)) if (held !== null) held.value = "";
	};
	const typed = () => {
		setFilled(trimText(textOf("value")) !== "");
		// Typing dismisses a refusal.
		if (adding?.kind === "refused") setAdding(null);
	};
	const checking = adding?.kind === "checking";
	const add = async (event: FormEvent) => {
		event.preventDefault();
		const draft = addDraft(line, { label: textOf("label"), value: textOf("value"), key: textOf("key"), checking });
		if (!draft.ready) return;
		clear("value", "key");
		setFilled(false);
		setAdding({ kind: "checking" });
		props.onChecking?.(true);
		const outcome = await client.ask({ type: "addProvider", fields: draft.fields });
		props.onChecking?.(false);
		if (outcome.kind === "done") {
			if (props.added === undefined) clear("label");
			setAdding({ kind: "added" });
		} else setAdding({ kind: "refused", outcome });
	};

	let status: ReactNode = null;
	if (adding?.kind === "added") status = props.added;
	else if (adding?.kind === "checking") status = <Status state={addState({ kind: "checking" })} />;
	else if (adding !== null) {
		const { outcome } = adding;
		const state = outcome.kind === "refused" ? addState({ kind: outcome.code }) : {};
		status = state.text === undefined ? <Refusal text={refusalOf(outcome)} /> : <Status state={state} />;
	}
	const url = (
		<input
			type="text"
			className="text field"
			aria-label="URL"
			name="value"
			placeholder={line.url ?? "URL"}
			spellCheck={false}
			onChange={typed}
		/>
	);
	return (
		<form className={props.className} ref={form} onSubmit={add} {...props.drop}>
			{props.spacer === true ? <span /> : null}
			<select
				aria-label="Kind"
				className="kind"
				value={kinds.indexOf(line)}
				onChange={(event) => {
					setPicked(Number(event.target.value));
					clear("value", "key");
					typed();
				}}
			>
				{GROUPS.map(([field, title]) => {
					const lines = kinds.flatMap((each, at) => (each.field === field ? [{ each, at }] : []));
					return lines.length === 0 ? null : (
						<optgroup key={field} label={title}>
							{lines.map(({ each, at }) => (
								<option key={`${each.kind} ${each.plan ?? ""}`} value={at}>
									{each.label}
								</option>
							))}
						</optgroup>
					);
				})}
			</select>
			<input type="text" className="text" aria-label="Label" name="label" placeholder="Label" maxLength={120} />
			{line.optionalKey === true ? (
				<span className="fields">
					{url}
					<KeyField name="key" placeholder="API key (if required)" onChange={typed} />
				</span>
			) : line.field === "url" ? (
				url
			) : (
				<KeyField name="value" placeholder="API key" onChange={typed} />
			)}
			<span className="actions">
				<ActionButton disabled={checking || !(filled || addDraft(line, BLANK).ready)}>Add</ActionButton>
				{status}
			</span>
		</form>
	);
}

/** Priority order; drag to reorder. The last line adds one. */
function ProviderList() {
	const { snapshot, edit } = useSettings();
	const { providers } = snapshot;
	const [open, setOpen] = useState<{ entry: string; opened: Opened } | null>(null);
	const { order, moving, row, last } = useOrder(
		providers.map(({ id }) => id),
		(entries) => edit({ type: "reorderProviders", entries }),
	);
	const openRow = (entry: string) => (opened: Opened | null) =>
		setOpen((current) => {
			if (opened !== null) return { entry, opened };
			return current?.entry === entry ? null : current;
		});
	return (
		<div className="providers">
			{order.flatMap((entry) => {
				const provider = providers.find(({ id }) => id === entry);
				if (provider === undefined) return [];
				return [
					<ProviderLine
						key={entry}
						provider={provider}
						moving={moving === entry}
						drag={row(entry)}
						opened={open?.entry === entry ? open.opened : null}
						onOpen={openRow(entry)}
					/>,
				];
			})}
			<AddForm className="provider add" spacer drop={last} />
		</div>
	);
}

/** `children` follow the list. */
export function Providers({ files, children }: { files: ProviderFiles; children?: ReactNode }) {
	const { client } = useSettings();
	const [refusal, setRefusal] = useState<string | null>(null);
	const importFile = async () => {
		const file = await files.open();
		if (file !== null) setRefusal(refusalOf(await client.ask({ type: "importProviders", file })));
	};
	const exportFile = async () => {
		const outcome = await client.ask({ type: "exportProviders" });
		setRefusal(refusalOf(outcome));
		if (outcome.kind === "done") files.save(outcome.value.file);
	};
	return (
		<Section
			title="Providers"
			links={
				<>
					<LinkButton onClick={() => void importFile()}>Import</LinkButton>
					<LinkButton onClick={() => void exportFile()}>Export</LinkButton>
				</>
			}
		>
			{refusal === null ? null : (
				<div className="notice">
					<Refusal text={refusal} />
				</div>
			)}
			<ProviderList />
			{children}
		</Section>
	);
}

/** `onChecking` tells when an add starts and ends. */
export function FirstProvider({ onChecking }: { onChecking?: (checking: boolean) => void }) {
	const { providers, kinds } = useSettings().snapshot;
	const added = providers.at(-1);
	return (
		<Row label="First provider">
			<AddForm
				className="first"
				added={added === undefined ? null : <Status state={providerRow(added, kinds).state} />}
				onChecking={onChecking}
			/>
		</Row>
	);
}
