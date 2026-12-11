import { utimesSync } from "node:fs";
import { countedIds } from "@nyaaai/contract/id";
import { canonicalJson, parseJson } from "@nyaaai/contract/json";
import { z } from "@nyaaai/contract/shape";
import {
	CliName,
	Command,
	Load,
	ModelWindow,
	SessionInfo,
	SessionLoad,
	SessionMessage,
	SessionRead,
	SessionRefused,
	StoreLoad,
} from "@nyaaai/contract/shapes/sessions";
import { steppedClock } from "@nyaaai/contract/time";
import { Refusal } from "@nyaaai/operator/cliSessions";
import { copilotCompacted, copilotCut } from "@nyaaai/operator/copilot/compact";
import { openCodeClone, openCodeCompacted, openCodeCut, openCodeSummary } from "@nyaaai/operator/opencode/compact";
import { RpcFailure, rpcLine, rpcLines, rpcNotice, rpcPeer, rpcRefusal, rpcRequest } from "@nyaaai/operator/rpc";
import {
	claudeRowLoad,
	copilotRowLoad,
	isLoaded,
	keepBytesOf,
	loadOf,
	NO_LOAD,
	openCodeLoad,
} from "@nyaaai/operator/sessionLoad";
import {
	CLIS,
	listSessions,
	readSession,
	type SessionOptions,
	sessionLoad,
	sessionMessages,
} from "@nyaaai/operator/sessions";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { dumped, plant, TreeEntry } from "@nyaaai/testkit/tree";
import { sessionCases } from "../caseSources/sessions";
import { codexStore } from "./codexKit";

////////////////////////////////
//  Functions & Helpers

/** No CLI is installed; every file has one time. */
function homeOf(root: string, tree: TreeEntry[], elsewhere = false): SessionOptions {
	plant(root, tree);
	for (const { path: below, text } of tree) if (text !== undefined) utimesSync(`${root}/${below}`, 0, 0);
	const env = { CLAUDE_CONFIG_DIR: `${root}/elsewhere/claude`, COPILOT_HOME: `${root}/elsewhere/copilot` };
	return { home: root, env: elsewhere ? env : {} };
}

////////////////////////////////
//  Group

export const sessions = caseGroup("sessions", {
	kinds: {
		list: kind(
			z.object({
				tree: z.array(TreeEntry),
				cli: CliName.exactOptional(),
				folder: z.string().exactOptional(),
				/** The CLIs' own variables name the stores. */
				elsewhere: z.literal(true).exactOptional(),
			}),
			/** By id. */
			z.object({ sessions: z.array(SessionInfo) }),
			async ({ tree, elsewhere, ...where }, context) => {
				const found = await listSessions(where, homeOf(context.tmp(), tree, elsewhere));
				return { sessions: found.sort((a, b) => (a.id < b.id ? -1 : 1)) };
			},
			{ context: true },
		),
		read: kind(
			/** An id or a file. */
			z.object({ tree: z.array(TreeEntry), cli: CliName, id: z.string(), file: z.literal(true).exactOptional() }),
			z.object({ result: z.union([SessionRead, SessionRefused]) }),
			async ({ tree, cli, id, file }, context) => {
				const root = context.tmp();
				const options = homeOf(root, tree);
				return { result: await readSession(file ? { cli, file: `${root}/${id}` } : { cli, id }, options) };
			},
			{ context: true },
		),
		messages: kind(
			z.object({ tree: z.array(TreeEntry), cli: CliName, id: z.string() }),
			z.object({ messages: z.array(SessionMessage), refused: SessionRefused.exactOptional() }),
			async ({ tree, cli, id }, context) => {
				const said = await sessionMessages(cli, id, homeOf(context.tmp(), tree));
				return said.ok ? { messages: said.messages } : { messages: [], refused: said };
			},
			{ context: true },
		),
		/** One CLI's move, with no version asked. */
		move: kind(
			z.object({ tree: z.array(TreeEntry), cli: CliName, id: z.string(), folder: z.string() }),
			/** The stores after, and every session by id. */
			z.object({
				tree: z.array(TreeEntry),
				sessions: z.array(SessionInfo),
				refused: SessionRefused.exactOptional(),
			}),
			async ({ tree, cli, id, folder }, context) => {
				const root = context.tmp();
				const options = homeOf(root, tree);
				const held = { home: root, env: { HOME: root }, programs: {}, secrets: [] };
				const refused = await CLIS[cli].move({ id, folder, program: "" }, held).then(
					() => undefined,
					(error: unknown) => {
						if (error instanceof Refusal) return error.refused;
						throw error;
					},
				);
				const found = await listSessions({}, options);
				return {
					tree: dumped(root),
					sessions: found.sort((a, b) => (a.id < b.id ? -1 : 1)),
					...(refused === undefined ? {} : { refused }),
				};
			},
			{ context: true },
		),
		/** A store's record as the load reader takes it: rows for Claude Code and Copilot, an export and a model list for OpenCode. */
		storeLoad: kind(
			z.object({
				cli: CliName,
				lines: z.array(z.string()).exactOptional(),
				text: z.string().exactOptional(),
				/** JSON. */
				models: z.string().exactOptional(),
			}),
			z.object({ held: StoreLoad }),
			({ cli, lines = [], text = "", models = "null" }) => ({
				held:
					cli === "opencode"
						? openCodeLoad(text, parseJson(models))
						: lines.reduce(cli === "claude" ? claudeRowLoad : copilotRowLoad, NO_LOAD),
			}),
		),
		/** An OpenCode export cut for a compaction, the clone above the cut, and the export with a summary in. Ids append counts. */
		openCodeCompact: kind(
			z.object({ text: z.string(), keepBytes: z.int().min(0), summary: z.string() }),
			z.object({
				keepId: z.string().exactOptional(),
				above: z.int().exactOptional(),
				model: z.string().exactOptional(),
				clone: z.string().exactOptional(),
				compacted: z.string().exactOptional(),
			}),
			({ text, keepBytes, summary }) => {
				const cut = openCodeCut(text, keepBytes);
				if (cut === undefined) return {};
				const ports = { ids: countedIds("n"), clock: steppedClock(1_794_535_200_000) };
				return {
					keepId: cut.keepId,
					above: cut.above.length,
					...(cut.model === undefined ? {} : { model: cut.model }),
					clone: openCodeClone(text, cut, ports.ids),
					compacted: openCodeCompacted(text, cut, summary, ports),
				};
			},
		),
		/** What OpenCode's own compaction left in a clone's export, past the messages it began with. */
		openCodeSummary: kind(
			z.object({ text: z.string(), standing: z.int().min(0) }),
			z.object({ summary: z.string().exactOptional(), failed: z.literal(true).exactOptional() }),
			({ text, standing }) => {
				const made = openCodeSummary(text, standing);
				if (made === undefined) return {};
				return made === "failed" ? { failed: true as const } : made;
			},
		),
		/** A Copilot session's events cut for a compaction, and the events with a summary in. Ids append counts. */
		copilotCompact: kind(
			z.object({ lines: z.array(z.string()), keepBytes: z.int().min(0), summary: z.string() }),
			z.object({
				from: z.int().exactOptional(),
				keep: z.int().exactOptional(),
				compacted: z.array(z.string()).exactOptional(),
			}),
			({ lines, keepBytes, summary }) => {
				const cut = copilotCut(lines, keepBytes);
				if (cut === undefined) return {};
				const ports = { ids: countedIds("n"), clock: steppedClock(1_794_535_200_000) };
				return { ...cut, compacted: copilotCompacted(lines, cut, summary, ports) };
			},
		),
		/** Whether a load compacts, and the bytes its window keeps. */
		compactShare: kind(
			z.object({ tokens: z.int().min(0), window: z.int().min(0) }),
			z.object({ loaded: z.boolean(), keepBytes: z.int() }),
			({ tokens, window }) => ({ loaded: isLoaded({ tokens, window }), keepBytes: keepBytesOf(window) }),
		),
		/** A peer's output in chunks, as the lines it holds and what each means. A result and params are canonical JSON. */
		rpcRead: kind(
			z.object({ chunks: z.array(z.string()) }),
			z.object({
				read: z.array(
					z.object({
						kind: z.enum(["answer", "refused", "notice", "request", "other"]),
						id: z.union([z.string(), z.number()]).exactOptional(),
						method: z.string().exactOptional(),
						message: z.string().exactOptional(),
						code: z.number().exactOptional(),
						held: z.string().exactOptional(),
					}),
				),
				rest: z.string(),
			}),
			({ chunks }) => {
				let rest = "";
				const read = chunks.flatMap((chunk) => {
					const split = rpcLines(rest, chunk);
					rest = split.rest;
					return split.lines.map((text) => {
						const { kind: what, ...line } = rpcLine(text);
						const { result, params, ...named } = line as { result?: unknown; params?: unknown };
						const held =
							what === "answer" ? result : what === "notice" || what === "request" ? params : undefined;
						return { kind: what, ...named, ...(held === undefined ? {} : { held: canonicalJson(held) }) };
					});
				});
				return { read, rest };
			},
		),
		/** The lines a host writes. `params` is JSON. */
		rpcWrite: kind(
			z.object({ id: z.int(), peer: z.union([z.string(), z.number()]), method: z.string(), params: z.string() }),
			z.object({ request: z.string(), notice: z.string(), refusal: z.string() }),
			({ id, peer, method, params }) => ({
				request: rpcRequest(id, method, parseJson(params)),
				notice: rpcNotice(method, parseJson(params)),
				refusal: rpcRefusal(peer),
			}),
		),
		codexStore,
		/** A peer run by `/bin/sh -c`, and how each step in order ended: a canonical JSON answer, or the failure's kind and message. */
		rpcPeer: kind(
			z.object({
				script: z.string(),
				steps: z.array(
					z.object({
						do: z.enum(["call", "notify", "notice"]),
						method: z.string(),
						timeoutMs: z.int().min(1).exactOptional(),
					}),
				),
			}),
			z.object({ ends: z.array(z.string()) }),
			async ({ script, steps }) => {
				const peer = rpcPeer({ program: "/bin/sh", args: ["-c", script], cwd: "/", env: {}, lifeline: true });
				const ends: string[] = [];
				for (const step of steps) {
					if (step.do === "notify") {
						peer.notify(step.method, null);
						ends.push("sent");
						continue;
					}
					const asked =
						step.do === "call"
							? peer.call(step.method, null, step.timeoutMs)
							: peer.notice(step.method, step.timeoutMs);
					ends.push(
						await asked.then(canonicalJson, (error: unknown) =>
							error instanceof RpcFailure ? `${error.kind}: ${error.message}` : "threw",
						),
					);
				}
				await peer.close();
				return { ends };
			},
		),
		loadOf: kind(
			z.object({ held: StoreLoad, windows: z.array(ModelWindow) }),
			z.object({ load: Load }),
			({ held, windows }) => ({ load: loadOf(held, windows) }),
		),
		/** A session's load from the stores of a tree. */
		load: kind(
			z.object({ tree: z.array(TreeEntry), cli: CliName, id: z.string(), windows: z.array(ModelWindow) }),
			z.object({ load: SessionLoad.exactOptional(), refused: SessionRefused.exactOptional() }),
			async ({ tree, cli, id, windows }, context) => {
				const made = await sessionLoad(cli, id, { ...homeOf(context.tmp(), tree), windows });
				return made.ok ? { load: made } : { refused: made };
			},
			{ context: true },
		),
		open: kind(
			z.object({ cli: CliName, id: z.string(), folder: z.string(), model: z.string().exactOptional() }),
			z.object({ open: Command }),
			({ cli, ...session }) => ({ open: CLIS[cli].open(session, `/bin/${CLIS[cli].command}`) }),
		),
	},
	sources: casesFor("sessions", sessionCases),
});
