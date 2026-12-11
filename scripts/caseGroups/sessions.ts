import { utimesSync } from "node:fs";
import { z } from "@nyaaai/contract/shape";
import {
	CliName,
	Command,
	SessionInfo,
	SessionMessage,
	SessionRead,
	SessionRefused,
} from "@nyaaai/contract/shapes/sessions";
import { Refusal } from "@nyaaai/operator/cliSessions";
import { CLIS, listSessions, readSession, type SessionOptions, sessionMessages } from "@nyaaai/operator/sessions";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { dumped, plant, TreeEntry } from "@nyaaai/testkit/tree";
import { sessionCases } from "../caseSources/sessions";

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
		open: kind(
			z.object({ cli: CliName, id: z.string(), folder: z.string(), model: z.string().exactOptional() }),
			z.object({ open: Command }),
			({ cli, ...session }) => ({ open: CLIS[cli].open(session, `/bin/${CLIS[cli].command}`) }),
		),
	},
	sources: casesFor("sessions", sessionCases),
});
