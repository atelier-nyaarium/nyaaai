import type { Ids } from "@nyaaai/contract/id";
import { jsString, stringifyJson } from "@nyaaai/contract/json";
import { numberText, roundHalfUp } from "@nyaaai/contract/number";
import type {
	BoundaryMeta,
	CutDone,
	CutPlan,
	CutRefusal,
	CutRefused,
	CutRequest,
	PickedTurn,
	RowMeta,
	SessionIndex,
	TurnPick,
} from "@nyaaai/contract/shapes/sessionCut";
import { collapseSpace, trimText, utf8Length } from "@nyaaai/contract/text";
import { type Clock, isoTime, parseIsoTime } from "@nyaaai/contract/time";
import { clearedNote, compactedSummary as compactedPrompt } from "../prompts";
import { absorbedText, callsOf, isBoundary, parseRow, type Row, textOf } from "./sessionRow";

export type {
	BoundaryMeta,
	CutDone,
	CutMode,
	CutPlan,
	CutRefusal,
	CutRefused,
	CutRequest,
	KeptFrom,
	PickedTurn,
	Preserved,
	RowMeta,
	SessionIndex,
	TurnPick,
} from "@nyaaai/contract/shapes/sessionCut";

////////////////////////////////
//  Interfaces & Types

export const CUT_CLI_VERSIONS: readonly string[] = ["2.1.323", "2.1.335", "2.1.345"];

export interface BuildInputs {
	sessionId: string;
	/** Clear or compact summary. */
	summaryText?: string;
	ids: Ids;
	clock: Clock;
}

interface SegmentRow {
	line: number;
	parent: unknown;
	summary: boolean;
}

export type Summarizer = (input: { standing: string | null; rows: string[] }) => Promise<string>;

export interface CutPorts {
	/** Repeatable, read-only LF rows. */
	read: () => AsyncIterable<string>;
	sourcePath: string;
	/** Creates without overwriting. */
	create: (sessionId: string, lines: AsyncIterable<string>) => Promise<void>;
	readBuilt: (sessionId: string) => AsyncIterable<string>;
	/** Removes rejected output. */
	discard: (sessionId: string) => Promise<void>;
	ids: Ids;
	clock: Clock;
	cliVersion: () => Promise<string>;
	summarize?: Summarizer;
}

////////////////////////////////
//  Functions & Helpers

const HEADER_TYPES = new Set(["mode", "permission-mode", "atis-latch", "session-owner"]);
/** Resume ignores request logs. */
const SKIPPED_TYPES = new Set(["api-request", "api-request-blob", "api-request-shape"]);
const SESSION_KEYS = new Set(["sessionId", "session_id"]);
const FOLDER_KEYS = new Set(["cwd"]);
/** Row-link keys. */
const POINTER_KEYS = ["leafUuid", "messageId", "snapshotMessageId"];

/** Keys follow CLI order. */
const BOUNDARY_KEYS = [
	"parentUuid",
	"logicalParentUuid",
	"isSidechain",
	"type",
	"subtype",
	"content",
	"level",
	"compactMetadata",
	"uuid",
	"timestamp",
	"userType",
	"entrypoint",
	"cwd",
	"sessionId",
	"version",
	"gitBranch",
];
/** Some compactions add these. A session with no slug has none to carry. */
const BOUNDARY_EXTRA_KEYS = ["isMeta", "dataFlowOn", "slug"];
const METADATA_KEYS = [
	"trigger",
	"preTokens",
	"postTokens",
	"cumulativeDroppedTokens",
	"durationMs",
	"preservedSegment",
	"preservedMessages",
];
const METADATA_EXTRA_KEYS = [
	"preCompactArtifactReadVersions",
	"preCompactOrganizations",
	"preCompactOrganizationsCoverStart",
];
const ENVELOPE_KEYS = ["userType", "entrypoint", "cwd", "version", "gitBranch", "slug"];
/** Maximum sent-message delay. */
const PICK_SLACK_MS = 2000;

export const refused = (reason: CutRefusal, detail: string): CutRefused => ({ ok: false, reason, detail });

const pointsOf = (row: Row): string[] =>
	POINTER_KEYS.map((key) => row[key]).filter((id): id is string => typeof id === "string");

/** Requires keys; rejects extras. */
const keysWithin = (value: unknown, required: string[], allowed: string[]) => {
	if (value === null || typeof value !== "object") return false;
	const keys = Object.keys(value as Row);
	return (
		required.every((key) => keys.includes(key)) &&
		keys.every((key) => required.includes(key) || allowed.includes(key))
	);
};

const counted = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);

const tokensOf = (bytes: number) => roundHalfUp(bytes / 4);

function stringEnd(text: string, from: number): number {
	let at = from + 1;
	while (at < text.length && text[at] !== '"') at += text[at] === "\\" ? 2 : 1;
	return at;
}

/** A row with the text value of each of its top-level `keys` replaced. The rest stays byte for byte. */
function retexted(text: string, keys: ReadonlySet<string>, value: string): string {
	const spans: Array<[number, number]> = [];
	let depth = 0;
	for (let at = 0; at < text.length; at += 1) {
		const char = text[at];
		if (char === "{" || char === "[") depth += 1;
		else if (char === "}" || char === "]") depth -= 1;
		else if (char === '"') {
			const end = stringEnd(text, at);
			const key = text.slice(at + 1, end);
			at = end;
			if (depth !== 1 || text[end + 1] !== ":" || !keys.has(key) || text[end + 2] !== '"') continue;
			const close = stringEnd(text, end + 2);
			spans.push([end + 2, close + 1]);
			at = close;
		}
	}
	let next = text;
	for (const [from, to] of spans.reverse()) next = next.slice(0, from) + stringifyJson(value) + next.slice(to);
	return next;
}

/** Top-level session IDs only. */
export const rehomed = (text: string, sessionId: string): string => retexted(text, SESSION_KEYS, sessionId);

/** The folder a row says it ran in. A row that names none stays as it is. */
export const refoldered = (text: string, folder: string): string => retexted(text, FOLDER_KEYS, folder);

/** The row above a kept one; across a compaction, the one listed before it. */
function keptAbove(segment: Map<string, SegmentRow>, preserved: string[], id: string): unknown {
	const parent = segment.get(id)?.parent as string;
	return segment.get(parent)?.summary === false ? parent : preserved[preserved.indexOf(id) - 1];
}

/** Calls open on the main line; a rewind takes back the turns below it. */
class OpenCalls {
	private turns = 0;
	/** Turns begun at or above each row. */
	private readonly places: Map<string, number>;
	/** Each with its turn. */
	private readonly open = new Map<string, number>();

	constructor(kept: readonly string[] = []) {
		this.places = new Map(kept.map((uuid) => [uuid, 0]));
	}

	get count(): number {
		return this.open.size;
	}

	/** Counts those above the row. */
	read(row: Row, message: string | undefined): number {
		if (row["isSidechain"] === true) return this.open.size;
		const { parentUuid: parent, uuid } = row;
		const above = parent === null ? 0 : (this.places.get(parent as string) ?? this.turns);
		const said = message !== undefined && row["isMeta"] !== true;
		if (said && row["type"] === "user") {
			for (const [id, turn] of this.open) if (turn > above) this.open.delete(id);
			this.turns = above + 1;
		}
		const count = this.open.size;
		const { opened, answered } = callsOf(row);
		for (const id of opened) this.open.set(id, this.turns);
		for (const id of answered) this.open.delete(id);
		// Any other row stands with its parent.
		const adds = said || row["type"] === "assistant" || answered.length > 0;
		if (typeof uuid === "string") this.places.set(uuid, adds ? this.turns : above);
		return count;
	}
}

/** Indexes boundary, header, tail. */
export async function indexSession(lines: AsyncIterable<string>): Promise<SessionIndex> {
	const header: Record<string, number> = {};
	let segment = new Map<string, SegmentRow>();
	let tail: RowMeta[] = [];
	let boundary: BoundaryMeta | null = null;
	let boundaries = 0;
	let standing: string | null = null;
	let open = new OpenCalls();
	let version: string | null = null;
	let unparsed = 0;
	let unreadable: number[] = [];
	let line = 0;

	for await (const text of lines) {
		line += 1;
		if (text.length === 0) continue;
		const row = parseRow(text);
		if (!row) {
			unparsed += 1;
			unreadable.push(line);
			continue;
		}
		const type = jsString(row["type"]);
		if (HEADER_TYPES.has(type)) header[type] = line;
		if (typeof row["version"] === "string") version = row["version"];
		const uuid = typeof row["uuid"] === "string" ? row["uuid"] : undefined;

		if (isBoundary(row)) {
			const meta = (row["compactMetadata"] ?? {}) as Row;
			const kept = (meta["preservedSegment"] ?? {}) as Row;
			const uuids = (meta["preservedMessages"] as Row | undefined)?.["uuids"] ?? [];
			const listed = Array.isArray(uuids) && uuids.every((id) => typeof id === "string");
			const preserved = listed ? (uuids as string[]) : [];
			const dropped = meta["cumulativeDroppedTokens"];
			const standingTokens = meta["postTokens"];
			const walk = new Set<string>();
			for (
				let id: unknown = kept["tailUuid"];
				typeof id === "string" && !walk.has(id);
				id = keptAbove(segment, preserved, id)
			) {
				walk.add(id);
				if (id === kept["headUuid"]) break;
			}
			boundary = {
				line,
				uuid: uuid ?? "",
				preserved,
				preservedLines: preserved
					.map((id) => segment.get(id)?.line)
					.filter((at): at is number => at !== undefined),
				preservedSound:
					preserved.every((id) => segment.has(id) && walk.has(id)) &&
					walk.size === preserved.length &&
					new Set(preserved).size === preserved.length,
				summaryLine: null,
				cumulativeDroppedTokens: counted(dropped) ? dropped : 0,
				postTokens: counted(standingTokens) ? standingTokens : 0,
				known:
					keysWithin(row, BOUNDARY_KEYS, BOUNDARY_EXTRA_KEYS) &&
					keysWithin(meta, METADATA_KEYS, METADATA_EXTRA_KEYS) &&
					listed &&
					counted(dropped) &&
					counted(standingTokens),
			};
			boundaries += 1;
			// The next compaction may keep them again.
			const again = new Map<string, SegmentRow>();
			for (const id of preserved) {
				const held = segment.get(id);
				if (held) again.set(id, held);
			}
			segment = again;
			tail = [];
			open = new OpenCalls(preserved);
			standing = null;
			unreadable = [];
		}
		if (uuid) segment.set(uuid, { line, parent: row["parentUuid"], summary: row["isCompactSummary"] === true });
		if (boundary && boundary.summaryLine === null && row["isCompactSummary"] === true) {
			boundary.summaryLine = line;
			standing = textOf(row) ?? null;
		}

		const opens =
			type === "user" && row["isCompactSummary"] !== true && row["isSidechain"] !== true
				? textOf(row)
				: undefined;
		const message = opens ?? absorbedText(row);
		tail.push({
			line,
			bytes: utf8Length(text) + 1,
			type,
			...(uuid ? { uuid } : {}),
			...(typeof row["timestamp"] === "string" ? { at: row["timestamp"] } : {}),
			openTools: open.read(row, message),
			delivered: message !== undefined,
			...(message !== undefined ? { text: message } : {}),
			points: pointsOf(row),
		});
	}
	tail.push({
		line: line + 1,
		bytes: 0,
		type: "end",
		openTools: open.count,
		delivered: false,
		points: [],
	});
	return { lines: line, unparsed, unreadable, version, header, boundary, boundaries, standing, tail };
}

/** Why no plan can read the file. */
function unfit(index: SessionIndex, cliVersion: string): CutRefused | null {
	if (index.tail.length < 2) return refused("no_rows", "The session file is empty.");
	if (
		!CUT_CLI_VERSIONS.includes(cliVersion) ||
		(index.version !== null && !CUT_CLI_VERSIONS.includes(index.version))
	) {
		return refused(
			"cli_version",
			CUT_CLI_VERSIONS.includes(cliVersion)
				? `The session file was written by Claude Code ${index.version}, which compacting does not support yet.`
				: `Claude Code ${cliVersion} is installed, which compacting does not support yet.`,
		);
	}
	if (index.boundary && !index.boundary.known)
		return refused("boundary_shape", "The session's last compaction is in a format compacting does not support.");
	return null;
}

const damaged = (index: SessionIndex, from: number, to: number) =>
	index.unreadable.some((line) => line >= from && line <= to);

const writes = (row: RowMeta) => !SKIPPED_TYPES.has(row.type);

const resolving = (range: RowMeta[], held: Set<string>) =>
	range.filter((row) => writes(row) && row.points.every((id) => held.has(id)));

const sizeOf = (range: RowMeta[]) => range.reduce((sum, row) => sum + row.bytes, 0);

const uuidsOf = (range: RowMeta[]) => range.map((row) => row.uuid).filter((id): id is string => id !== undefined);

const headerLinesOf = (index: SessionIndex) => Object.values(index.header).sort((a, b) => a - b);

const unresolved = () =>
	refused("preserved_unresolved", "Messages the last compaction kept are missing from the session file.");

const nothingAbove = () => refused("nothing_above", "There is nothing above this message to compact.");

/** Where a chosen message stands. */
function targetAt(index: SessionIndex, rows: RowMeta[], targetUuid: string | undefined): number | CutRefused {
	const at = rows.findIndex((row) => row.uuid !== undefined && row.uuid === targetUuid);
	const target = rows[at];
	if (!target) {
		return index.boundary
			? refused("target_compacted", "This message is from before the session's last compaction.")
			: refused("target_missing", "This message is not in the session file.");
	}
	if (!target.delivered) return refused("target_not_turn_start", "This row is not a message the session received.");
	if (target.openTools > 0)
		return refused(
			"target_mid_tool",
			"A tool call above this message is still open, so the session cannot be cut here.",
		);
	return at;
}

/** Rows a cut at `at` would compact. */
const rowsAbove = (index: SessionIndex, rows: RowMeta[], at: number) =>
	rows.slice(0, at).filter((row) => row.line > (index.boundary?.summaryLine ?? 0) && row.uuid !== undefined);

/** Keeps `rows` behind what the last compaction kept. */
function asTheyStand(index: SessionIndex, rows: RowMeta[]): CutPlan {
	const live = index.boundary;
	const preservedLines = live?.preservedLines ?? [];
	const kept = resolving(rows, new Set([...(live?.preserved ?? []), ...uuidsOf(rows)]));
	return {
		ok: true,
		mode: "trim",
		headerLines: headerLinesOf(index),
		keptLines: [...preservedLines, ...kept.map((row) => row.line)].sort((a, b) => a - b),
		preserved: null,
		foldLines: [],
		keptBytes: sizeOf(kept),
		droppedBytes: 0,
		droppedRows: live ? live.line - 1 - preservedLines.length : 0,
		from: null,
	};
}

/** A session that ends just above a message. */
export function planClone(
	index: SessionIndex,
	request: { targetUuid: string },
	cliVersion: string,
): CutPlan | CutRefused {
	const refusal = unfit(index, cliVersion);
	if (refusal) return refusal;
	const rows = index.tail.slice(0, -1);
	const at = targetAt(index, rows, request.targetUuid);
	if (typeof at !== "number") return at;
	if (index.boundary && !index.boundary.preservedSound) return unresolved();
	if (damaged(index, 0, (rows[at] as RowMeta).line))
		return refused("unreadable_rows", "The session file has a damaged row above this message.");
	if (rowsAbove(index, rows, at).length === 0) return nothingAbove();
	return asTheyStand(index, rows.slice(0, at));
}

export function planCut(index: SessionIndex, request: CutRequest, cliVersion: string): CutPlan | CutRefused {
	const refusal = unfit(index, cliVersion);
	if (refusal) return refusal;
	const rows = index.tail.slice(0, -1);
	const end = index.tail.at(-1) as RowMeta;
	const live = index.boundary;
	const torn = () => refused("unreadable_rows", "The session file has a damaged row after this message.");

	if (request.mode === "trim") {
		if (!live) return refused("nothing_to_trim", "This session has never compacted.");
		if (!live.preservedSound) return unresolved();
		if (damaged(index, live.line, end.line)) return torn();
		return asTheyStand(index, rows);
	}

	const at = targetAt(index, rows, request.targetUuid);
	if (typeof at !== "number") return at;
	const target = rows[at] as RowMeta;
	let through = rows.length - 1;
	if (request.endBefore !== undefined) {
		const marker = request.endBefore;
		const stop = rows.findIndex((row, i) => i > at && row.delivered && row.text?.includes(marker) === true);
		if (stop < 0) return refused("end_missing", "The compact request is not in the session file.");
		if (rows.slice(stop + 1).some((row) => row.delivered))
			return refused(
				"late_message",
				"A message reached the session while it wrote its summary, and it would be lost.",
			);
		through = stop - 1;
	} else if (request.throughUuid !== undefined) {
		through = rows.findIndex((row) => row.uuid === request.throughUuid);
	}
	if (through < at) return refused("target_missing", "The kept part would end above where it starts.");
	if (damaged(index, target.line, (rows[through] as RowMeta).line)) return torn();
	if (!request.liveTail && (rows[through + 1] ?? end).openTools > 0)
		return refused("tail_mid_tool", "The kept part would end inside an open tool call.");
	const above = rowsAbove(index, rows, at);
	if (above.length === 0) return nothingAbove();

	const range = rows.slice(at, through + 1);
	const chain = uuidsOf(range);
	const kept = resolving(range, new Set(chain));
	return {
		ok: true,
		mode: request.mode,
		headerLines: headerLinesOf(index),
		keptLines: kept.map((row) => row.line),
		preserved: { head: chain[0] as string, tail: chain.at(-1) as string, uuids: chain },
		foldLines: [...(live?.preservedLines ?? []), ...above.filter(writes).map((row) => row.line)],
		keptBytes: sizeOf(kept),
		droppedBytes: sizeOf(rows) - sizeOf(kept),
		droppedRows: above.length + (live?.preservedLines.length ?? 0),
		from: { at: target.at ?? null, text: target.text ?? "" },
	};
}

export async function* buildCut(
	plan: CutPlan,
	index: SessionIndex,
	lines: AsyncIterable<string>,
	inputs: BuildInputs,
): AsyncGenerator<string> {
	const header = new Set(plan.headerLines);
	const kept = new Set(plan.keptLines);
	const headers: string[] = [];
	const body: string[] = [];
	let envelope: Row = {};
	let position: unknown;
	let line = 0;
	for await (const text of lines) {
		line += 1;
		if (header.has(line)) headers.push(rehomed(text, inputs.sessionId));
		if (!kept.has(line)) continue;
		body.push(rehomed(text, inputs.sessionId));
		const row = parseRow(text);
		if (typeof row?.["uuid"] === "string") envelope = row;
		if (row?.["turnPosition"] !== undefined) position = row["turnPosition"];
	}
	yield* headers;
	yield* body;
	if (!plan.preserved) return;

	const boundaryUuid = inputs.ids.newId();
	const summaryUuid = inputs.ids.newId();
	const at = isoTime(inputs.clock.nowMs());
	if (at === undefined) throw new Error("the clock is outside the time range");
	const carried = Object.fromEntries(ENVELOPE_KEYS.map((key) => [key, envelope[key]]));
	const before = tokensOf(plan.keptBytes + plan.droppedBytes) + (index.boundary?.postTokens ?? 0);
	const after = Math.min(before, tokensOf(plan.keptBytes + utf8Length(inputs.summaryText ?? "")));
	const boundary: Row = {
		parentUuid: null,
		logicalParentUuid: plan.preserved.tail,
		isSidechain: false,
		type: "system",
		subtype: "compact_boundary",
		content: "Conversation compacted",
		level: "info",
		compactMetadata: {
			trigger: "manual",
			preTokens: before,
			postTokens: after,
			cumulativeDroppedTokens: (index.boundary?.cumulativeDroppedTokens ?? 0) + before - after,
			durationMs: 1,
			preservedSegment: { headUuid: plan.preserved.head, anchorUuid: summaryUuid, tailUuid: plan.preserved.tail },
			preservedMessages: { anchorUuid: summaryUuid, uuids: plan.preserved.uuids, allUuids: plan.preserved.uuids },
		},
		uuid: boundaryUuid,
		timestamp: at,
		userType: carried["userType"],
		entrypoint: carried["entrypoint"],
		cwd: carried["cwd"],
		sessionId: inputs.sessionId,
		version: carried["version"],
		gitBranch: carried["gitBranch"],
		slug: carried["slug"],
	};
	yield stringifyJson(boundary);
	yield stringifyJson({
		parentUuid: boundaryUuid,
		isSidechain: false,
		promptId: inputs.ids.newId(),
		type: "user",
		message: { role: "user", content: inputs.summaryText ?? "" },
		isVisibleInTranscriptOnly: true,
		isCompactSummary: true,
		uuid: summaryUuid,
		timestamp: at,
		...(position !== undefined ? { turnPosition: position } : {}),
		session_id: inputs.sessionId,
		userType: carried["userType"],
		entrypoint: carried["entrypoint"],
		cwd: carried["cwd"],
		sessionId: inputs.sessionId,
		version: carried["version"],
		gitBranch: carried["gitBranch"],
		slug: carried["slug"],
	});
}

/** Paired cuts validate calls; trims preserve source. A clone may hold no compaction. */
export async function verifyCut(
	lines: AsyncIterable<string>,
	sessionId: string,
	paired: boolean,
	compacted = true,
): Promise<string[]> {
	const problems: string[] = [];
	const seen = new Map<string, number>();
	const pointers: Array<{ line: number; id: string }> = [];
	let boundary: { line: number; row: Row } | null = null;
	let afterBoundary: Row | null = null;
	const calls = new Set<string>();
	let line = 0;
	for await (const text of lines) {
		line += 1;
		const row = parseRow(text);
		if (!row) {
			problems.push(`line ${line} does not parse`);
			continue;
		}
		if (SKIPPED_TYPES.has(jsString(row["type"]))) problems.push(`line ${line} is a request log row`);
		for (const key of SESSION_KEYS) {
			if (typeof row[key] === "string" && row[key] !== sessionId)
				problems.push(`line ${line} names another session`);
		}
		for (const id of pointsOf(row)) pointers.push({ line, id });
		// Other rows without an id may stand between.
		const told = typeof row["uuid"] === "string" || row["type"] === "user" || row["type"] === "assistant";
		if (boundary && !afterBoundary && told) afterBoundary = row;
		if (isBoundary(row)) {
			if (boundary) problems.push(`line ${line} is a second compaction row`);
			boundary = { line, row };
			afterBoundary = null;
		}
		if (typeof row["uuid"] === "string") seen.set(row["uuid"], line);
		const made = callsOf(row);
		for (const id of made.opened) calls.add(id);
		if (paired && made.answered.some((id) => !calls.has(id))) {
			problems.push(`line ${line} answers a call that is not in the file`);
		}
	}
	for (const { line: at, id } of pointers)
		if (!seen.has(id)) problems.push(`line ${at} names a row that is not in the file`);
	if (!boundary) return compacted ? [...problems, "no compaction row"] : problems;

	const meta = (boundary.row["compactMetadata"] ?? {}) as Row;
	const segment = (meta["preservedSegment"] ?? {}) as Row;
	const messages = (meta["preservedMessages"] ?? {}) as Row;
	const held = messages["uuids"] ?? [];
	if (!Array.isArray(held)) problems.push("the preserved rows are not a list");
	const uuids: unknown[] = Array.isArray(held) ? held : [];
	const places = uuids.map((id) => (typeof id === "string" ? seen.get(id) : undefined));
	if (places.some((at) => at === undefined || at > boundary.line))
		problems.push("a preserved row is missing or after the compaction row");
	if (places.some((at, i) => i > 0 && (at ?? 0) < (places[i - 1] ?? 0)))
		problems.push("preserved rows are not in conversation order");
	if (uuids.length > 0 && (segment["headUuid"] !== uuids[0] || segment["tailUuid"] !== uuids.at(-1))) {
		problems.push("the preserved segment's ends are not its rows' ends");
	}
	if (boundary.row["parentUuid"] !== null) problems.push("the compaction row has a parent");
	const summary =
		afterBoundary?.["isCompactSummary"] === true && afterBoundary["parentUuid"] === boundary.row["uuid"]
			? afterBoundary
			: null;
	if (!summary) problems.push("no summary follows the compaction row");
	else if (summary["uuid"] !== segment["anchorUuid"] || summary["uuid"] !== messages["anchorUuid"]) {
		problems.push("the summary is not the compaction row's anchor");
	}
	return problems;
}

/** The turn a compaction by size cuts above: the earliest whose tail fits `keepBytes`, else the last. */
export function pickBySize(index: SessionIndex, keepBytes: number): string | undefined {
	let pick: string | undefined;
	let tail = 0;
	for (let at = index.tail.length - 1; at >= 0; at -= 1) {
		const row = index.tail[at] as RowMeta;
		tail += row.bytes;
		if (!row.delivered || row.openTools !== 0 || row.uuid === undefined) continue;
		if (pick !== undefined && tail > keepBytes) break;
		pick = row.uuid;
	}
	return pick;
}

/** Text or latest eligible turn. */
export function pickTurn(
	index: SessionIndex,
	pick: TurnPick,
	bodyOf: (text: string) => string = (text) => text,
): PickedTurn | null {
	const starts = index.tail.filter(
		(row): row is RowMeta & { uuid: string } => row.delivered && row.openTools === 0 && row.uuid !== undefined,
	);
	const timeOf = (row: RowMeta) => (row.at === undefined ? Number.NaN : parseIsoTime(row.at));
	if (pick.text !== undefined && collapseSpace(pick.text).length > 0) {
		const wanted = collapseSpace(pick.text);
		const named = starts
			.filter((row) => collapseSpace(bodyOf(row.text ?? "")) === wanted)
			.map((row) => ({ row, gap: Math.abs(timeOf(row) - pick.at) }))
			.filter((held) => !Number.isNaN(held.gap))
			.sort((a, b) => a.gap - b.gap)[0];
		if (named) return { uuid: named.row.uuid, exact: true };
	}
	// Sent messages start later.
	const slack = pick.text === undefined ? 0 : PICK_SLACK_MS;
	const before = starts.filter((row) => timeOf(row) <= pick.at + slack).at(-1);
	return before ? { uuid: before.uuid, exact: false } : null;
}

/** CLI-shaped compact summary. */
export function compactedSummary(summary: string, sourcePath: string): string {
	return compactedPrompt({ summary: trimText(summary), sourcePath });
}

/** Standing text; cleared note. */
export function clearedSummary(standing: string | null, plan: CutPlan, sourcePath: string): string {
	const note = clearedNote({ rows: numberText(plan.droppedRows), sourcePath });
	return standing ? `${standing}\n\n${note}` : note;
}

/** Caller relaunches the CLI. */
export async function cutSession(ports: CutPorts, request: CutRequest): Promise<CutDone | CutRefused> {
	const index = await indexSession(ports.read());
	const plan = planCut(index, request, await ports.cliVersion());
	if (!plan.ok) return plan;

	let summaryText: string | undefined;
	if (plan.mode === "clear") summaryText = clearedSummary(index.standing, plan, ports.sourcePath);
	if (plan.mode === "compact") {
		let summary = request.summaryText;
		if (summary === undefined) {
			if (!ports.summarize) return refused("summary_needed", "No summary was handed over.");
			const fold = new Set(plan.foldLines);
			const rows: string[] = [];
			let line = 0;
			for await (const text of ports.read()) {
				line += 1;
				if (fold.has(line)) rows.push(text);
			}
			summary = await ports.summarize({ standing: index.standing, rows });
		}
		if (trimText(summary).length === 0) return refused("summary_needed", "The summary is empty.");
		summaryText = request.summaryAsIs ? summary : compactedSummary(summary, ports.sourcePath);
	}
	return { ok: true, sessionId: await createSession(ports, index, plan, summaryText), plan };
}

/** Builds a plan's session and reads it back. */
export async function createSession(
	ports: CutPorts,
	index: SessionIndex,
	plan: CutPlan,
	summaryText?: string,
): Promise<string> {
	const sessionId = ports.ids.newId();
	await ports.create(
		sessionId,
		buildCut(plan, index, ports.read(), {
			sessionId,
			ids: ports.ids,
			clock: ports.clock,
			...(summaryText !== undefined ? { summaryText } : {}),
		}),
	);
	const paired = plan.preserved !== null;
	const compacted = paired || index.boundary !== null;
	const planned = plan.headerLines.length + plan.keptLines.length + (paired ? 2 : 0);
	let held = 0;
	async function* counted() {
		for await (const line of ports.readBuilt(sessionId)) {
			held += 1;
			yield line;
		}
	}
	const problems = await verifyCut(counted(), sessionId, paired, compacted).catch(async (error: unknown) => {
		// Preserves the first error.
		await ports.discard(sessionId).catch(() => undefined);
		throw error;
	});
	if (held !== planned) problems.unshift(`it holds ${numberText(held)} of ${numberText(planned)} rows`);
	if (problems.length > 0) {
		await ports.discard(sessionId);
		throw new Error(`the built session file failed its read-back: ${problems.slice(0, 4).join("; ")}`);
	}
	return sessionId;
}
