// A session's load, from what its CLI recorded: the input of its last request.

import { canonicalJson, parseJson } from "@nyaaai/contract/json";
import { roundHalfUp } from "@nyaaai/contract/number";
import type { Load, ModelWindow, StoreLoad } from "@nyaaai/contract/shapes/sessions";
import { utf8Length } from "@nyaaai/contract/text";
import { isBoundary, parseRow } from "./claude/sessionRow";
import { rowOf, rowsOf, textAt } from "./handoffReader";

////////////////////////////////
//  Constants

/** A model whose id starts so, for a CLI that records no window. */
export const WINDOWS: readonly (readonly [string, number])[] = [["claude-", 200_000]];

export const DEFAULT_WINDOW = 200_000;

/** A token of an estimate. */
const TOKEN_BYTES = 4;

export const NO_LOAD: StoreLoad = { bytes: 0 };

////////////////////////////////
//  Functions & Helpers

/** A count a record holds; none is 0. */
function countAt(row: unknown, key: string): number {
	const value = rowOf(row)?.[key];
	return typeof value === "number" && Number.isSafeInteger(value) && value > 0 ? value : 0;
}

const withBytes = (held: StoreLoad, line: string): StoreLoad => ({ ...held, bytes: held.bytes + utf8Length(line) + 1 });

/** A request's count in place of the one held. A window stays only with its model. */
function counted(held: StoreLoad, tokens: number, model: string | undefined, window: number): StoreLoad {
	const named = model ?? held.model;
	return {
		tokens,
		...(named === undefined ? {} : { model: named }),
		...(window > 0 ? { window } : {}),
		bytes: held.bytes,
	};
}

/** One row of a Claude Code session file. A compaction starts again from the count it left. */
export function claudeRowLoad(held: StoreLoad, line: string): StoreLoad {
	const row = parseRow(line);
	if (row === null) return withBytes(held, line);
	if (isBoundary(row)) {
		const left = countAt(row["compactMetadata"], "postTokens");
		return {
			...(left > 0 ? { tokens: left } : {}),
			...(held.model === undefined ? {} : { model: held.model }),
			bytes: utf8Length(line) + 1,
		};
	}
	const next = withBytes(held, line);
	if (row["type"] !== "assistant" || row["isSidechain"] === true) return next;
	const message = rowOf(row["message"]);
	const usage = message?.["usage"];
	const tokens =
		countAt(usage, "input_tokens") +
		countAt(usage, "cache_creation_input_tokens") +
		countAt(usage, "cache_read_input_tokens");
	// A row the CLI wrote itself counts nothing.
	return tokens === 0 ? next : counted(next, tokens, textAt(message, "model"), 0);
}

/** One event of a Copilot session. Its input already counts what the cache held. */
export function copilotRowLoad(held: StoreLoad, line: string): StoreLoad {
	const next = withBytes(held, line);
	const row = parseRow(line);
	if (row?.["type"] !== "session.usage_record") return next;
	const usage = rowOf(row["data"])?.["usage"];
	const tokens = countAt(usage, "inputTokens");
	return tokens === 0 ? next : counted(next, tokens, textAt(usage, "model"), countAt(usage, "maxPromptTokens"));
}

/** An OpenCode export, and the models its service lists. Its input leaves out what the cache held. */
export function openCodeLoad(text: string, models: unknown): StoreLoad {
	const messages = rowsOf(rowOf(parseJson(text))?.["messages"]);
	// A compaction starts again from its summary and the messages it kept.
	const at = messages.findLastIndex(
		(message) => message["type"] === "compaction" && message["status"] === "completed",
	);
	const keep = at < 0 ? undefined : textAt(messages[at]?.["metadata"], "keepID");
	const kept = keep === undefined ? -1 : messages.findIndex((message) => message["id"] === keep);
	const bytes =
		at < 0 ? utf8Length(text) : utf8Length(canonicalJson(messages.slice(kept < 0 || kept > at ? at : kept)));
	const last = messages
		.slice(at + 1)
		.findLast((message) => message["type"] === "assistant" && countAt(message["tokens"], "input") > 0);
	if (last === undefined) return { bytes };
	const tokens = last["tokens"];
	const cache = rowOf(tokens)?.["cache"];
	const provider = textAt(last["model"], "providerID");
	const id = textAt(last["model"], "id");
	const limit = rowsOf(models).find(
		(model) => id !== undefined && textAt(model, "id") === id && textAt(model, "providerID") === provider,
	)?.["limit"];
	return counted(
		{ bytes },
		countAt(tokens, "input") + countAt(cache, "read") + countAt(cache, "write"),
		id === undefined ? undefined : provider === undefined ? id : `${provider}/${id}`,
		countAt(limit, "input") || countAt(limit, "context"),
	);
}

/** The count, else bytes over 4. The window: the host's for the model, the CLI's own, the table's, the default. */
export function loadOf(held: StoreLoad, windows: readonly ModelWindow[] = []): Load {
	const { model } = held;
	const host = windows.find((entry) => entry.model === model)?.window;
	const table = WINDOWS.find(([prefix]) => model?.startsWith(prefix) === true)?.[1];
	const [window, windowFrom]: [number, Load["windowFrom"]] =
		host !== undefined
			? [host, "host"]
			: held.window !== undefined
				? [held.window, "cli"]
				: table !== undefined
					? [table, "table"]
					: [DEFAULT_WINDOW, "default"];
	return {
		tokens: held.tokens ?? roundHalfUp(held.bytes / TOKEN_BYTES),
		counted: held.tokens === undefined ? "estimate" : "cli",
		window,
		windowFrom,
		...(model === undefined ? {} : { model }),
	};
}
