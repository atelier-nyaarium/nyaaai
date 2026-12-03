// What a provider's row and the add form say.

import type { EntryFields, KeyState, KindLine, ProviderView } from "@nyaaai/contract/shapes/provider";
import { trimText } from "@nyaaai/contract/text";

////////////////////////////////
//  Interfaces & Types

export type Tone = "ok" | "warn" | "bad";

export interface StateText {
	tone?: Tone;
	text?: string;
}

export type RowAction = "balance" | "extraUsage" | "editUrl" | "editKey" | "remove";

export interface ProviderRow {
	kindLabel: string;
	label: string;
	state: StateText;
	facts?: string;
	/** Only where the kind offers it. */
	extraUsage?: boolean;
	actions: RowAction[];
}

/** The add form as typed. */
export interface AddTyped {
	label: string;
	/** A key or a URL, as the line's `field` says. */
	value: string;
	/** A URL kind's optional key. */
	key: string;
	/** An add is being checked. */
	checking: boolean;
}

/** What an add gives. */
export interface AddFields extends Pick<EntryFields, "kind" | "plan" | "label" | "url"> {
	secret?: string;
}

export interface AddDraft {
	/** The form may be sent. */
	ready: boolean;
	fields: AddFields;
}

////////////////////////////////
//  Constants

const INSECURE: StateText = { tone: "warn", text: "Key not sent over http" };

////////////////////////////////
//  Functions & Helpers

/** The line of its kind and plan, else of its kind. */
function lineOf(view: ProviderView, lines: readonly KindLine[]): KindLine | undefined {
	return (
		lines.find((line) => line.kind === view.kind && line.plan === view.plan) ??
		lines.find((line) => line.kind === view.kind)
	);
}

function stateText(state: KeyState, kindLabel: string, url: boolean): StateText {
	switch (state.kind) {
		case "none":
			return url ? {} : { text: "No key" };
		case "checking":
			return { text: "Checking" };
		case "ok":
			return { tone: "ok" };
		case "rejected":
		case "invalid":
			return { tone: "bad", text: "Rejected" };
		case "unreachable":
			return url ? { tone: "bad", text: "Unreachable" } : { tone: "warn", text: `${kindLabel} unreachable` };
		case "foreign":
			return { tone: "warn", text: `Key is for ${state.for}` };
		case "insecure":
			return INSECURE;
	}
}

/** A kind with no line reads as its name. */
export function providerRow(view: ProviderView, lines: readonly KindLine[]): ProviderRow {
	const line = lineOf(view, lines);
	const kindLabel = line?.label ?? view.kind;
	const url = line?.field === "url";
	const stored = view.status.kind !== "none" && view.status.kind !== "checking";
	const actions: RowAction[] = [];
	if (view.balance === true && stored) actions.push("balance");
	if (view.extraUsage !== undefined) actions.push("extraUsage");
	if (url) actions.push("editUrl");
	if (line?.field === "key" || line?.optionalKey === true) actions.push("editKey");
	actions.push("remove");
	return {
		kindLabel,
		label: view.label,
		state: stateText(view.status, kindLabel, url),
		...(view.facts === undefined ? {} : { facts: view.facts }),
		...(view.extraUsage === undefined ? {} : { extraUsage: view.extraUsage }),
		actions,
	};
}

/** The add line's check, then why it added nothing. */
export function addState(state: KeyState | null): StateText {
	switch (state?.kind) {
		case "checking":
			return { text: "Checking" };
		case "rejected":
			return { tone: "bad", text: "Rejected" };
		case "unreachable":
			return { tone: "warn", text: "Unreachable" };
		case "invalid":
			return { tone: "bad", text: "Not a URL" };
		case "insecure":
			return INSECURE;
		default:
			return {};
	}
}

/** Blank fields are left out. */
export function addDraft(line: KindLine, typed: AddTyped): AddDraft {
	const url = line.field === "url";
	const value = trimText(typed.value);
	const secret = url ? (line.optionalKey === true ? trimText(typed.key) : "") : value;
	return {
		ready: !typed.checking && (value !== "" || (url && line.url !== undefined)),
		fields: {
			kind: line.kind,
			...(line.plan === undefined ? {} : { plan: line.plan }),
			label: trimText(typed.label),
			...(url && value !== "" ? { url: value } : {}),
			...(secret === "" ? {} : { secret }),
		},
	};
}
