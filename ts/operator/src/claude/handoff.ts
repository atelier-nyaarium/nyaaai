// Claude Code sessions as handoffs.

import {
	callInput,
	callResult,
	cleanerOf,
	isCallRecord,
	paragraphs,
	type TextEdit,
	turnTexts,
	wholeInput,
} from "@nyaaai/contract/handoff";
import { handoffLeftOut } from "@nyaaai/contract/prompts";
import type { Handoff, HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { trimText } from "@nyaaai/contract/text";
import { type HandoffOptions, madeHandoff, textAt, unreadable } from "../handoffReader";
import {
	absorbedText,
	besideResults,
	callPartsOf,
	isBoundary,
	parseRow,
	partsOf,
	type Row,
	resultText,
	textOf,
} from "./sessionRow";

////////////////////////////////
//  Interfaces & Types

export interface ClaudeHandoffOptions extends HandoffOptions {
	/** Cleans a message's text; `sessionBody` when absent. */
	bodyOf?: TextEdit;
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

type Ended = Pick<Handoff, "summary" | "entries" | "files" | "unfinished">;

////////////////////////////////
//  Constants

/** The input key that names the file. */
const EDIT_TOOLS = new Map([
	["Write", "file_path"],
	["Edit", "file_path"],
	["NotebookEdit", "notebook_path"],
]);

const LOCAL_COMMAND = "<command-name>";

const FILE_PARTS = new Set(["image", "document"]);

/** A channel carries the person's messages. */
const PERSON_ORIGINS = ["human", "channel"];

////////////////////////////////
//  Functions & Helpers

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

const originOf = (row: Row): string | undefined =>
	textAt(row["origin"], "kind") ?? textAt((row["attachment"] as Row | undefined)?.["origin"], "kind");

const fileNote = (part: Row): string => {
	const kind = textAt(part, "type") ?? "";
	return FILE_PARTS.has(kind) ? handoffLeftOut({ kind }) : "";
};

/** The CLI's own notes have no origin. */
function messageOf(row: Row): string | undefined {
	if (row["type"] !== "user") return absorbedText(row);
	const text = besideResults(row, fileNote);
	const own = row["isMeta"] === true && originOf(row) === undefined;
	return own && !isCallRecord(text ?? "") ? undefined : text;
}

/** A row's message, when a person sent it. */
export function personText(row: Row): string | undefined {
	const said = messageOf(row);
	if (said === undefined || isCallRecord(said) || said.startsWith(LOCAL_COMMAND)) return undefined;
	if (!PERSON_ORIGINS.includes(originOf(row) ?? "human")) return undefined;
	const text = trimText(sessionBody(said));
	return text === "" ? undefined : text;
}

function answersOf(row: Row, clean: TextEdit, inputOf: typeof callInput): HeldEntry[] {
	const { opened } = callPartsOf(row);
	return partsOf(row).flatMap((part): HeldEntry[] => {
		const text = part["type"] === "text" ? (textAt(part, "text") ?? "") : "";
		if (trimText(text) !== "") return [{ entry: { kind: "answer", text: clean(text) } }];
		if (!opened.includes(part)) return [];
		const name = textAt(part, "name") ?? "";
		const key = EDIT_TOOLS.get(name);
		const file = key === undefined ? undefined : textAt(part["input"], key);
		return [
			{
				entry: { kind: "call", name: clean(name), input: inputOf(part["input"], clean) },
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
	private summed = false;
	/** Newest first; a compaction may keep one. */
	private summaries: Array<{ uuid: string; text: string }> = [];

	constructor(
		private readonly clean: TextEdit,
		private readonly bodyOf: TextEdit,
		/** Cuts no input or result short. */
		private readonly whole = false,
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
		this.summaries = this.summaries.filter(({ uuid }) => listed.includes(uuid));
		this.summed = false;
	}

	/** Whether the row is part of the conversation. */
	private adds(row: Row, above: number): boolean {
		const uuid = textAt(row, "uuid");
		if (row["isCompactSummary"] === true) {
			const text = textOf(row);
			if (text === undefined || this.summed) return false;
			this.summaries.unshift({ uuid: uuid ?? "", text: this.clean(text) });
			this.summed = true;
			return false;
		}
		if (row["type"] === "assistant") {
			const failed = row["isApiErrorMessage"] === true;
			const written = !failed && textAt(row["message"], "model") !== "<synthetic>";
			const entries = written ? answersOf(row, this.clean, this.whole ? wholeInput : callInput) : [];
			if (failed || entries.length > 0) this.held.push({ uuid, entries });
			return true;
		}
		const { answered } = callPartsOf(row);
		for (const part of answered) {
			const text = resultText(part, fileNote);
			this.results.set(part["tool_use_id"] as string, {
				text: this.whole ? this.clean(text) : callResult(text, this.clean),
				failed: part["is_error"] === true,
			});
		}

		const answers = answered.length > 0;
		const said = messageOf(row);
		if (said === undefined) return answers;
		const text = this.clean(isCallRecord(said) ? said : this.bodyOf(said));
		if (trimText(text) === "") return answers || this.dropsCommand(textAt(row, "parentUuid"));
		const begins = row["type"] === "user" && !answers;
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

	end(): Ended {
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
			...(this.summaries.length === 0 ? {} : { summary: paragraphs(this.summaries.map(({ text }) => text)) }),
			entries,
			files: [...files],
			unfinished: last !== undefined && last.entries.at(-1)?.entry.kind !== "answer",
		};
	}
}

/** Absent when a row that stands is damaged. */
async function readSession(
	lines: AsyncIterable<string>,
	standing: Standing,
): Promise<{ sessionId: string | undefined; version: string | undefined; ended: Ended } | undefined> {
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

	return damaged ? undefined : { sessionId, version, ended: standing.end() };
}

/** What a session file holds since its last compaction. */
export async function handoffOfClaude(
	lines: AsyncIterable<string>,
	options: ClaudeHandoffOptions,
): Promise<HandoffMade | HandoffRefused> {
	const clean = cleanerOf(options.secrets);
	const held = await readSession(lines, new Standing(clean, options.bodyOf ?? sessionBody));
	if (!held) return unreadable();
	const { sessionId, version, ended } = held;
	const from = {
		cli: "Claude Code",
		...(sessionId === undefined ? {} : { sessionId }),
		...(version === undefined ? {} : { version }),
		path: clean(options.path),
	};
	return madeHandoff({ from, ...ended }, clean, options.maxBytes);
}

/** The summary and the rows kept beside it, uncut; absent when one is damaged. */
export async function foldedClaude(lines: AsyncIterable<string>): Promise<string | undefined> {
	const held = await readSession(lines, new Standing((text) => text, sessionBody, true));
	return held && paragraphs([held.ended.summary ?? "", ...turnTexts(held.ended.entries)]);
}
