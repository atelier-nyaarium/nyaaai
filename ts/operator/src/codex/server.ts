// One sitting with `codex app-server`.

import { Refusal, type SessionContext } from "../cliSessions";
import { RpcFailure, type RpcPeer, rpcPeer } from "../rpc";

////////////////////////////////
//  Interfaces & Types

/** The calls a store makes. Each rejects with a `Refusal`. */
export interface CodexSitting {
	call(method: string, params: unknown): Promise<unknown>;
	/** The oldest notice of that method not yet taken. Nothing when none comes in `waitMs`. */
	notice(method: string, waitMs: number): Promise<unknown>;
}

////////////////////////////////
//  Constants

const NAME = "Codex";

/** Who greets the server. */
const CLIENT = { name: "nyaaai", version: "0" };

////////////////////////////////
//  Functions & Helpers

function refusalOf(error: unknown): unknown {
	if (!(error instanceof RpcFailure)) return error;
	return error.kind === "refused"
		? new Refusal("cli_refused", `${NAME} refused: ${error.message}`)
		: new Refusal("failed", `${NAME}'s app server did not answer. ${error.message}`);
}

/** A sitting over a peer. */
export function sittingOf(peer: Pick<RpcPeer, "call" | "notice">, timeoutMs?: number): CodexSitting {
	const asked = async (wait: Promise<unknown>): Promise<unknown> => {
		try {
			return await wait;
		} catch (error) {
			throw refusalOf(error);
		}
	};
	return {
		call: (method, params) => asked(peer.call(method, params, timeoutMs)),
		notice: (method, waitMs) =>
			asked(
				peer.notice(method, waitMs).catch((error: unknown) => {
					if (error instanceof RpcFailure && error.kind === "timeout") return undefined;
					throw error;
				}),
			),
	};
}

////////////////////////////////
//  Functions

/** Starts the server, greets it, runs `work` and ends it. The experimental calls are on: a store's are among them. */
export async function codexSitting<T>(
	program: string,
	context: SessionContext,
	work: (sitting: CodexSitting) => Promise<T>,
): Promise<T> {
	const { signal, timeoutMs } = context;
	signal?.throwIfAborted();
	const env: Record<string, string> = {};
	for (const [name, value] of Object.entries(context.env)) if (value !== undefined) env[name] = value;
	const peer = rpcPeer({
		program,
		args: ["app-server"],
		cwd: context.home,
		env,
		// Windows holds a tree only through the consumer's launcher.
		lifeline: process.platform !== "win32",
	});
	const stopped = (): void => void peer.close();
	signal?.addEventListener("abort", stopped, { once: true });
	try {
		const sitting = sittingOf(peer, timeoutMs);
		await sitting.call("initialize", { clientInfo: CLIENT, capabilities: { experimentalApi: true } });
		peer.notify("initialized", null);
		const made = await work(sitting);
		signal?.throwIfAborted();
		return made;
	} catch (error) {
		signal?.throwIfAborted();
		throw error;
	} finally {
		signal?.removeEventListener("abort", stopped);
		await peer.close();
	}
}
