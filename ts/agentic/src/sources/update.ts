// A fetch from either kind of place, and a later fetch of a source the lock holds.

import type { FetchRefused, Lock, Place, SourceKind, StoreCaps } from "@nyaaai/contract/shapes/sources";
import type { Clock } from "@nyaaai/contract/time";
import { type Fetched, fetchLocal, type LocalPorts } from "./fetch";
import { fetchGitHub, type GitHubPorts } from "./github";
import { type Taken, takeFetch } from "./lock";
import { refusal, STORE_CAPS } from "./store";

////////////////////////////////
//  Interfaces & Types

export interface SourcePorts extends LocalPorts, GitHubPorts {
	clock: Pick<Clock, "nowMs">;
}

/** The next lock, what the fetch came to, and the hash fetched. */
export type Checked = ({ ok: true; hash: string } & Taken) | FetchRefused;

////////////////////////////////
//  Functions & Helpers

export function fetchSource(
	ports: LocalPorts & GitHubPorts,
	place: Place,
	as?: SourceKind,
	caps: StoreCaps = STORE_CAPS,
	skills?: readonly string[],
): Promise<Fetched> {
	return place.kind === "local"
		? fetchLocal(ports, place, as, caps, skills)
		: fetchGitHub(ports, place, as, caps, skills);
}

/** Fetches a held source again as the kind it is, and takes what came by its update policy. */
export async function checkUpdate(
	ports: SourcePorts,
	lock: Lock,
	id: string,
	caps: StoreCaps = STORE_CAPS,
): Promise<Checked> {
	const source = lock.sources.find((held) => held.id === id);
	if (source === undefined) return refusal("missing");
	const fetched = await fetchSource(ports, source.place, source.what, caps, source.skills);
	if (!fetched.ok) return fetched;
	const { hash, sha } = fetched;
	const content = { hash, ...(sha === undefined ? {} : { sha }), fetchedMs: ports.clock.nowMs() };
	const taken = takeFetch(lock, id, content);
	return typeof taken === "string" ? refusal("missing") : { ok: true, hash, ...taken };
}
