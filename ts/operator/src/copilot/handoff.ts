// GitHub Copilot CLI sessions as handoffs.

import { callInput, callResult, cleanerOf, type TextEdit } from "@nyaaai/contract/handoff";
import { parseJson } from "@nyaaai/contract/json";
import type { HandoffEntry, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { trimText } from "@nyaaai/contract/text";
import {
	type HandoffCall,
	type HandoffOptions,
	madeHandoff,
	type Row,
	rowOf,
	rowsOf,
	textAt,
	unreadable,
} from "../handoffReader";

////////////////////////////////
//  Interfaces & Types

/** One message the model saw; a tool result has no entries. */
interface HeldMessage {
	entries: HandoffEntry[];
	files: string[];
}

/** What stood when a compaction began. */
interface Compaction {
	messages: number;
	/** Last messages it keeps. */
	kept: number;
	damaged: number;
}

////////////////////////////////
//  Functions & Helpers

/** What stands since the last compaction. */
class Standing {
	damaged = 0;
	private summary: string | undefined;
	private messages: HeldMessage[] = [];
	private calls = new Map<string, HandoffCall>();
	private compactions = new Map<string, Compaction>();
	private running = false;
	private aborted = false;

	constructor(private readonly clean: TextEdit) {}

	read(row: Row): void {
		const data = rowOf(row["data"]) ?? {};
		switch (row["type"]) {
			case "user.message":
				this.messages.push({ entries: this.messageOf(data, textAt(row, "timestamp")), files: [] });
				break;
			case "assistant.message": {
				const text = textAt(data, "content") ?? "";
				this.messages.push({
					entries: trimText(text) === "" ? [] : [{ kind: "answer", text: this.clean(text) }],
					files: [],
				});
				for (const call of rowsOf(data["toolRequests"])) this.call(call, textAt(call, "name"));
				break;
			}
			case "tool.execution_start":
				// A program's own calls are not the model's.
				if (data["programToolCallId"] === undefined) this.call(data, textAt(data, "toolName"));
				break;
			case "tool.execution_complete":
				this.result(data);
				break;
			case "assistant.turn_start":
				this.running = true;
				this.aborted = false;
				break;
			case "assistant.turn_end":
				this.running = false;
				break;
			case "abort":
				this.aborted = true;
				break;
			case "session.compaction_start": {
				const kept = data["retainedInputMessages"];
				this.compactions.set(textAt(data, "compactionAttemptId") ?? "", {
					messages: this.messages.length,
					kept: typeof kept === "number" ? kept : 0,
					damaged: this.damaged,
				});
				break;
			}
			case "session.compaction_complete":
				this.compact(data);
				break;
			case "session.context_cleared":
				this.summary = undefined;
				this.messages = [];
				this.compactions.clear();
				this.damaged = 0;
				break;
		}
	}

	private messageOf(data: Row, time: string | undefined): HandoffEntry[] {
		const text = textAt(data, "content") ?? "";
		const source = textAt(data, "source");
		// A skill's text is hidden.
		if (trimText(text) === "" || source?.startsWith("skill-")) return [];
		return [
			{
				kind: "message",
				text: this.clean(text),
				...(time === undefined ? {} : { time }),
				...(source === undefined ? {} : { origin: this.clean(source) }),
			},
		];
	}

	/** A call is asked for, then started. */
	private call(row: Row, name = ""): void {
		const id = textAt(row, "toolCallId");
		if (id === undefined || this.calls.has(id)) return;
		const input = callInput(row["arguments"], this.clean);
		const entry: HandoffCall = { kind: "call", name: this.clean(name), input };
		this.calls.set(id, entry);
		this.last().entries.push(entry);
	}

	private result(data: Row): void {
		const call = this.calls.get(textAt(data, "toolCallId") ?? "");
		if (call) {
			const text = textAt(data["result"], "content") ?? textAt(data["error"], "message") ?? "";
			call.result = callResult(text, this.clean);
			this.messages.push({ entries: [], files: [] });
		}
		for (const edit of rowsOf(data["fileEdits"])) {
			const file = textAt(edit, "path");
			if (file !== undefined) this.last().files.push(this.clean(file));
		}
	}

	private last(): HeldMessage {
		const last = this.messages.at(-1) ?? { entries: [], files: [] };
		if (this.messages.length === 0) this.messages.push(last);
		return last;
	}

	/** Rows after its start are live. */
	private compact(data: Row): void {
		const summary = textAt(data, "summaryContent");
		if (data["success"] !== true || summary === undefined) return;
		const { messages, kept, damaged } = this.compactions.get(textAt(data, "compactionAttemptId") ?? "") ?? {
			messages: this.messages.length,
			kept: 0,
			damaged: this.damaged,
		};
		this.summary = this.clean(summary);
		this.messages = this.messages.slice(Math.max(0, messages - kept));
		if (kept === 0) this.damaged -= damaged;
		this.compactions.clear();
	}

	end() {
		const entries = this.messages.flatMap((message) => message.entries);
		const last = entries.at(-1);
		return {
			...(this.summary === undefined ? {} : { summary: this.summary }),
			entries,
			files: [...new Set(this.messages.flatMap((message) => message.files))],
			unfinished: this.running || this.aborted || (last !== undefined && last.kind !== "answer"),
		};
	}
}

/** What an `events.jsonl` holds since its last compaction. */
export async function handoffOfCopilot(
	lines: AsyncIterable<string>,
	options: HandoffOptions,
): Promise<HandoffMade | HandoffRefused> {
	const clean = cleanerOf(options.secrets);
	const standing = new Standing(clean);
	let sessionId: string | undefined;
	let version: string | undefined;

	for await (const line of lines) {
		if (line.length === 0) continue;
		const row = rowOf(parseJson(line));
		if (!row) standing.damaged += 1;
		// A sub-agent's row names it.
		if (!row || row["agentId"] !== undefined) continue;
		if (row["type"] === "session.start") {
			sessionId = textAt(row["data"], "sessionId");
			version = textAt(row["data"], "copilotVersion");
		}
		standing.read(row);
	}

	if (standing.damaged > 0) return unreadable();
	const from = {
		cli: "GitHub Copilot CLI",
		...(sessionId === undefined ? {} : { sessionId }),
		...(version === undefined ? {} : { version }),
		path: clean(options.path),
	};
	return madeHandoff({ from, ...standing.end() }, clean, options.maxBytes);
}
