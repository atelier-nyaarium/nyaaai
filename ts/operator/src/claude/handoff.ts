// Claude Code sessions as handoffs.

import { stringifyJson } from "@nyaaai/contract/json";
import { scrubSpellings, secretSpellings } from "@nyaaai/contract/secret";
import type {
	Handoff,
	HandoffEntry,
	HandoffMade,
	HandoffRefusal,
	HandoffRefused,
} from "@nyaaai/contract/shapes/handoff";
import { trimText } from "@nyaaai/contract/text";
import { cappedHandoff, HANDOFF_MAX_BYTES, shortInput, shortResult } from "../handoff";
import { absorbedText, callPartsOf, isBoundary, parseRow, partsOf, type Row, resultText, textOf } from "./sessionRow";

////////////////////////////////
//  Interfaces & Types

type TextEdit = (text: string) => string;

export interface ClaudeHandoffOptions {
	/** The transcript's path. */
	path: string;
	/** Known secrets; each becomes `[key]` in every text. */
	secrets?: readonly string[];
	/** Cleans a message's text; `sessionBody` when absent. */
	bodyOf?: TextEdit;
	/** `HANDOFF_MAX_BYTES` when absent. */
	maxBytes?: number;
}

interface HeldEntry {
	entry: HandoffEntry;
	/** A call's id. */
	id?: string;
	/** The file an edit call names. */
	file?: string;
}

interface HeldRow {
	uuid: string | undefined;
	/** Its number, when it begins a turn. */
	turn?: number;
	/** None for an API error. */
	entries: HeldEntry[];
}

interface Result {
	text: string;
	failed: boolean;
}

////////////////////////////////
//  Constants

/** The input key that names the file. */
const EDIT_TOOLS = new Map([
	["Write", "file_path"],
	["Edit", "file_path"],
	["NotebookEdit", "notebook_path"],
]);

const LOCAL_COMMAND = "<command-name>";

////////////////////////////////
//  Functions & Helpers

const refused = (reason: HandoffRefusal, detail: string): HandoffRefused => ({ ok: false, reason, detail });

/** An unclosed block stays. */
function withoutBlocks(text: string, tag: string): string {
	const [open, close] = [`<${tag}>`, `</${tag}>`];
	let out = "";
	let from = 0;
	for (;;) {
		const start = text.indexOf(open, from);
		const end = start < 0 ? -1 : text.indexOf(close, start);
		if (end < 0) return out + text.slice(from);
		out += text.slice(from, start);
		from = end + close.length;
	}
}

/** Drops system reminders; a message that is only local command output becomes empty. */
export function sessionBody(text: string): string {
	const said = withoutBlocks(text, "system-reminder");
	const typed = withoutBlocks(withoutBlocks(said, "local-command-stdout"), "local-command-stderr");
	if (trimText(typed) === "") return "";
	return said === text ? text : trimText(said);
}

/** Edits every text and key. */
function edited(value: unknown, edit: TextEdit): unknown {
	if (typeof value === "string") return edit(value);
	if (Array.isArray(value)) return value.map((item) => edited(item, edit));
	if (value === null || typeof value !== "object") return value;
	return Object.fromEntries(Object.entries(value).map(([key, item]) => [edit(key), edited(item, edit)]));
}

const textAt = (row: unknown, key: string): string | undefined => {
	const value = (row as Row | null | undefined)?.[key];
	return typeof value === "string" ? value : undefined;
};

const originOf = (row: Row): string | undefined =>
	textAt(row["origin"], "kind") ?? textAt((row["attachment"] as Row | undefined)?.["origin"], "kind");

/** The CLI's own notes have no origin. */
const messageOf = (row: Row): string | undefined =>
	row["type"] === "user" && (row["isMeta"] !== true || originOf(row) !== undefined) ? textOf(row) : absorbedText(row);

function answersOf(row: Row, clean: TextEdit): HeldEntry[] {
	const { opened } = callPartsOf(row);
	return partsOf(row).flatMap((part): HeldEntry[] => {
		const text = part["type"] === "text" ? (textAt(part, "text") ?? "") : "";
		if (trimText(text) !== "") return [{ entry: { kind: "answer", text: clean(text) } }];
		if (!opened.includes(part)) return [];
		const name = textAt(part, "name") ?? "";
		const key = EDIT_TOOLS.get(name);
		const file = key === undefined ? undefined : textAt(part["input"], key);
		const input = shortInput(stringifyJson(edited(part["input"] ?? {}, clean)));
		return [
			{
				entry: { kind: "call", name: clean(name), input },
				id: part["id"] as string,
				...(file === undefined ? {} : { file: clean(file) }),
			},
		];
	});
}

/** What stands since the last compaction. */
class Standing {
	private held: HeldRow[] = [];
	private results = new Map<string, Result>();
	private turns = 0;
	/** Turns begun at or above each row. */
	private places = new Map<string, number>();
	private summary: string | undefined;

	constructor(
		private readonly clean: TextEdit,
		private readonly bodyOf: TextEdit,
	) {}

	read(row: Row): void {
		const bounds = isBoundary(row);
		if (bounds) this.compact(row);
		const root = row["parentUuid"] === null && !bounds;
		const above = root ? 0 : (this.places.get(textAt(row, "parentUuid") ?? "") ?? this.turns);
		// A row that adds nothing stands with its parent.
		const place = this.adds(row, above) ? this.turns : above;
		const uuid = textAt(row, "uuid");
		if (uuid !== undefined) this.places.set(uuid, place);
	}

	/** Keeps the preserved rows, in the boundary's order. */
	private compact(row: Row): void {
		const meta = row["compactMetadata"] as { preservedMessages?: { uuids?: unknown } } | undefined;
		const uuids = meta?.preservedMessages?.uuids;
		const listed = Array.isArray(uuids) ? uuids.filter((uuid): uuid is string => typeof uuid === "string") : [];
		const above = new Map(this.held.map((kept) => [kept.uuid, kept]));
		this.held = [];
		this.turns = 0;
		this.places = new Map();
		for (const uuid of new Set(listed)) {
			const kept = above.get(uuid);
			if (kept?.turn !== undefined) kept.turn = ++this.turns;
			if (kept) this.held.push(kept);
			this.places.set(uuid, this.turns);
		}
		const calls = new Set(this.held.flatMap((kept) => kept.entries.map((entry) => entry.id)));
		this.results = new Map([...this.results].filter(([id]) => calls.has(id)));
		this.summary = undefined;
	}

	/** Whether the row is part of the conversation. */
	private adds(row: Row, above: number): boolean {
		const uuid = textAt(row, "uuid");
		if (row["isCompactSummary"] === true) {
			const text = textOf(row);
			if (text !== undefined) this.summary ??= this.clean(text);
			return false;
		}
		if (row["type"] === "assistant") {
			const failed = row["isApiErrorMessage"] === true;
			const written = !failed && textAt(row["message"], "model") !== "<synthetic>";
			const entries = written ? answersOf(row, this.clean) : [];
			if (failed || entries.length > 0) this.held.push({ uuid, entries });
			return true;
		}
		const { answered } = callPartsOf(row);
		for (const part of answered)
			this.results.set(part["tool_use_id"] as string, {
				text: shortResult(this.clean(resultText(part))),
				failed: part["is_error"] === true,
			});
		if (answered.length > 0) return true;

		const said = messageOf(row);
		if (said === undefined) return false;
		const text = this.clean(this.bodyOf(said));
		if (trimText(text) === "") return this.dropsCommand(textAt(row, "parentUuid"));
		const begins = row["type"] === "user";
		if (begins) this.begin(above);
		const time = textAt(row, "timestamp");
		const origin = originOf(row);
		const entry: HandoffEntry = {
			kind: "message",
			text,
			...(time === undefined ? {} : { time }),
			...(origin === undefined ? {} : { origin: this.clean(origin) }),
		};
		this.held.push({ uuid, ...(begins ? { turn: this.turns } : {}), entries: [{ entry }] });
		return true;
	}

	/** Drops the turns begun below the new one's parent. */
	private begin(above: number): void {
		if (above < this.turns) {
			const from = this.held.findIndex((kept) => kept.turn === above + 1);
			this.held = this.held.slice(0, from);
			this.turns = above;
		}
		this.turns += 1;
	}

	/** A local command goes with its output. */
	private dropsCommand(parent: string | undefined): boolean {
		const last = this.held.at(-1);
		if (last?.turn === undefined || last.uuid === undefined || last.uuid !== parent) return false;
		const asked = last.entries[0]?.entry;
		if (asked?.kind !== "message" || !asked.text.startsWith(LOCAL_COMMAND)) return false;
		this.held.pop();
		this.turns -= 1;
		return true;
	}

	end(): Pick<Handoff, "summary" | "entries" | "files" | "unfinished"> {
		const files = new Set<string>();
		const entries = this.held.flatMap((kept) =>
			kept.entries.map(({ entry, id, file }): HandoffEntry => {
				const result = id === undefined ? undefined : this.results.get(id);
				if (entry.kind !== "call" || !result) return entry;
				if (file !== undefined && !result.failed) files.add(file);
				return { ...entry, result: result.text };
			}),
		);
		const last = this.held.at(-1);
		return {
			...(this.summary === undefined ? {} : { summary: this.summary }),
			entries,
			files: [...files],
			unfinished: last !== undefined && last.entries.at(-1)?.entry.kind !== "answer",
		};
	}
}

/** What a session file holds since its last compaction. */
export async function handoffOfClaude(
	lines: AsyncIterable<string>,
	options: ClaudeHandoffOptions,
): Promise<HandoffMade | HandoffRefused> {
	const spellings = (options.secrets ?? []).flatMap((secret) => secretSpellings(secret));
	const clean: TextEdit = (text) => (spellings.length === 0 ? text : scrubSpellings(text, spellings));
	const standing = new Standing(clean, options.bodyOf ?? sessionBody);
	let sessionId: string | undefined;
	let version: string | undefined;
	let damaged = false;

	for await (const line of lines) {
		if (line.length === 0) continue;
		const row = parseRow(line);
		if (!row) damaged = true;
		if (!row || row["isSidechain"] === true) continue;
		if (isBoundary(row)) damaged = false;
		sessionId = textAt(row, "sessionId") ?? sessionId;
		version = textAt(row, "version") ?? version;
		standing.read(row);
	}

	if (damaged) return refused("unreadable_rows", "The session file has a damaged row.");
	const held = standing.end();
	if (held.summary === undefined && held.entries.length === 0)
		return refused("no_conversation", "The session file holds no conversation.");
	const from = {
		cli: "Claude Code",
		...(sessionId === undefined ? {} : { sessionId }),
		...(version === undefined ? {} : { version }),
		path: clean(options.path),
	};
	return { ok: true, handoff: cappedHandoff({ from, ...held, left: 0 }, options.maxBytes ?? HANDOFF_MAX_BYTES) };
}
