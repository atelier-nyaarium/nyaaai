// Refusals and model states as a person reads them.

import type { ModelView } from "@nyaaai/contract/shapes/model";
import type { KindLine } from "@nyaaai/contract/shapes/provider";

////////////////////////////////
//  Interfaces & Types

/** Every refusal of a settings edit or a model test. */
export type RefusalCode =
	| "invalid"
	| "rejected"
	| "unreachable"
	| "noKey"
	| "keyUnread"
	| "notOffered"
	| keyof typeof TEXTS;

/** What a refusal is about. */
export interface RefusalAbout {
	/** The provider's label. */
	provider?: string;
	/** The field a person typed. */
	field?: KindLine["field"];
	/** The list's label. */
	list?: string;
}

////////////////////////////////
//  Constants

const TEXTS = {
	insecure: "Key not sent over http.",
	changed: "That provider was changed.",
	missing: "That provider was removed.",
	noEffort: "The model does not offer that effort.",
	notInTable: "That model is not in the table.",
	notAdded: "That model was not added manually.",
	notPassed: "Only a model that passed its test can be added.",
	notRecordable: "Not a model to record.",
	badRecord: "The test result does not parse.",
	testRunning: "A test is already running.",
	noLister: "No provider here lists models to test.",
	untestable: "That model cannot be tested here.",
	noTools: "This model has no tool support.",
	noZdrHost: "No zero-retention host takes tools for that model.",
} as const;

const STATUS_TEXTS: Readonly<Record<ModelView["status"], string>> = {
	ok: "",
	retired: "Retired",
	noZdrHost: "No zero-retention host",
	noTools: "No tool support",
	unknown: "Not in the catalog",
};

////////////////////////////////
//  Functions & Helpers

export function refusalText(code: RefusalCode, about: RefusalAbout = {}): string {
	const { field } = about;
	const provider = about.provider ?? "The provider";
	const typed = field === "url" ? "URL" : "key";
	const key = about.provider === undefined ? "key" : `${about.provider} key`;
	switch (code) {
		case "invalid":
			return `Not a ${field === undefined ? "valid value" : typed}.`;
		case "rejected":
			return `${provider} rejected the ${typed}.`;
		case "unreachable":
			return `${provider} is unreachable.${field === undefined ? "" : ` The ${typed} was not saved.`}`;
		case "notOffered":
			return `That model is not on the ${about.list === undefined ? "" : `${about.list} `}list.`;
		case "noKey":
			return `Set a working ${key} first.`;
		case "keyUnread":
			return `The ${key} could not be read.`;
		default:
			return TEXTS[code];
	}
}

/** Blank when all is well. */
export function statusText(view: Pick<ModelView, "status" | "dataKept">): string {
	return STATUS_TEXTS[view.dataKept === true ? "noZdrHost" : view.status];
}
