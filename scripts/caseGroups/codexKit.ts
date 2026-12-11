// Codex kinds: a thread as a handoff, a seed, and the store over a scripted app server.

import { canonicalJson, parseJson } from "@nyaaai/contract/json";
import { z } from "@nyaaai/contract/shape";
import { Handoff, HandoffMade, HandoffRefused } from "@nyaaai/contract/shapes/handoff";
import { SessionInfo, SessionRead, SessionRefused, StoreLoad } from "@nyaaai/contract/shapes/sessions";
import { Refusal } from "@nyaaai/operator/cliSessions";
import { handoffOfCodex } from "@nyaaai/operator/codex/handoff";
import { codexRollout } from "@nyaaai/operator/codex/rollout";
import { codexSeed } from "@nyaaai/operator/codex/seed";
import type { CodexSitting } from "@nyaaai/operator/codex/server";
import {
	codexCompact,
	codexFind,
	codexList,
	codexLoad,
	codexMove,
	codexRead,
	codexWrite,
	type RolloutLines,
} from "@nyaaai/operator/codex/sessions";
import { kind } from "@nyaaai/testkit/caseGroup";

////////////////////////////////
//  Shapes

/** One answer of the app server, in the order asked: a result as JSON, else a refusal's message. */
const Answer = z.object({
	method: z.string(),
	result: z.string().exactOptional(),
	refused: z.string().exactOptional(),
});
type Answer = z.infer<typeof Answer>;

const Notice = z.object({ method: z.string(), params: z.string() });
type Notice = z.infer<typeof Notice>;

const Call = z.discriminatedUnion("do", [
	z.object({ do: z.literal("list"), folder: z.string().exactOptional() }),
	z.object({ do: z.literal("find"), id: z.string() }),
	z.object({ do: z.literal("read"), id: z.string() }),
	z.object({ do: z.literal("write"), handoff: Handoff, folder: z.string(), model: z.string().exactOptional() }),
	z.object({ do: z.literal("move"), id: z.string(), folder: z.string() }),
	z.object({ do: z.literal("load"), id: z.string() }),
	z.object({ do: z.literal("compact"), id: z.string(), keepBytes: z.int().min(0) }),
]);
type Call = z.infer<typeof Call>;

/** What one call made. A find that finds none and a move make nothing. `compacted` is the new thread's id. */
const Made = z.object({
	listed: z.array(SessionInfo).exactOptional(),
	found: SessionInfo.exactOptional(),
	read: SessionRead.exactOptional(),
	written: z.string().exactOptional(),
	load: StoreLoad.exactOptional(),
	compacted: z.string().exactOptional(),
});
type Made = z.infer<typeof Made>;

////////////////////////////////
//  Constants

const PATH = "/sessions/old.jsonl";

////////////////////////////////
//  Functions & Helpers

async function* each(rows: readonly string[]): AsyncGenerator<string> {
	yield* rows;
}

/** Answers in order. A call its script does not name next is refused as `failed`. */
function scripted(answers: Answer[], notices: Notice[], asked: string[]): CodexSitting {
	return {
		async call(method, params) {
			asked.push(`${method} ${canonicalJson(params)}`);
			const next = answers.shift();
			if (next?.method !== method) throw new Refusal("failed", `Unscripted: ${method}`);
			if (next.refused !== undefined) throw new Refusal("cli_refused", `Codex refused: ${next.refused}`);
			return parseJson(next.result ?? "null");
		},
		async notice(method) {
			asked.push(`notice ${method}`);
			const at = notices.findIndex((held) => held.method === method);
			return at < 0 ? undefined : parseJson(notices.splice(at, 1)[0]?.params ?? "null");
		},
	};
}

async function made(call: Call, sitting: CodexSitting, lines: RolloutLines): Promise<Made> {
	switch (call.do) {
		case "list":
			return { listed: await codexList(sitting, call.folder === undefined ? {} : { folder: call.folder }) };
		case "find": {
			const found = await codexFind(sitting, call.id);
			return found === undefined ? {} : { found };
		}
		case "read":
			return { read: await codexRead(sitting, call.id, lines) };
		case "write": {
			const { handoff, folder, model } = call;
			return {
				written: await codexWrite(sitting, handoff, { folder, ...(model === undefined ? {} : { model }) }),
			};
		}
		case "move":
			await codexMove(sitting, call);
			return {};
		case "load":
			return { load: await codexLoad(sitting, call.id, lines) };
		case "compact":
			return { compacted: await codexCompact(sitting, { id: call.id, keepBytes: call.keepBytes }, lines) };
	}
}

////////////////////////////////
//  Kinds

/** A thread and its turns as JSON, and its rollout's lines. */
export const ofCodex = kind(
	z.object({
		thread: z.string(),
		turns: z.string(),
		rollout: z.array(z.string()),
		maxBytes: z.int().min(0).exactOptional(),
	}),
	z.object({ result: z.union([HandoffMade, HandoffRefused]) }),
	async ({ thread, turns, rollout, ...options }) => {
		const held = parseJson(turns);
		const rows = Array.isArray(held) ? held : [];
		return {
			result: handoffOfCodex(parseJson(thread), rows, await codexRollout(each(rollout)), {
				path: PATH,
				...options,
			}),
		};
	},
);

/** `items` is canonical JSON. */
export const codexSeedKind = kind(
	z.object({ handoff: Handoff }),
	z.object({ name: z.string(), items: z.string() }),
	({ handoff }) => {
		const { name, items } = codexSeed(handoff);
		return { name, items: canonicalJson(items) };
	},
);

/** The rollout rows a seed's items become, and no turn. */
export async function codexThereAndBack(handoff: Handoff): Promise<HandoffMade | HandoffRefused> {
	const rows = codexSeed(handoff).items.map((payload) =>
		JSON.stringify({
			type: "response_item",
			metadata: { retained_source: { id: { turn_id: "auto-compact-0" } } },
			payload,
		}),
	);
	return handoffOfCodex({ id: "t1", cliVersion: "0.164.0" }, [], await codexRollout(each(rows)), { path: PATH });
}

/**
 * One call of the store. `asked` is each request as its method and canonical params,
 * and each notice waited for as `notice` and its method. A rollout file not given does not read.
 */
export const codexStore = kind(
	z.object({
		call: Call,
		answers: z.array(Answer),
		notices: z.array(Notice),
		rollouts: z.array(z.object({ file: z.string(), lines: z.array(z.string()) })),
	}),
	Made.extend({ asked: z.array(z.string()), refused: SessionRefused.exactOptional() }),
	async ({ call, answers, notices, rollouts }) => {
		const asked: string[] = [];
		const lines: RolloutLines = async function* (file) {
			const held = rollouts.find((rollout) => rollout.file === file);
			if (held === undefined) throw new Error("No such file.");
			yield* held.lines;
		};
		try {
			return { ...(await made(call, scripted([...answers], [...notices], asked), lines)), asked };
		} catch (error) {
			if (error instanceof Refusal) return { asked, refused: error.refused };
			throw error;
		}
	},
);
