// What a host does with its sources: the lock's file and the store, changed one call at a time.

import type { Ids } from "@nyaaai/contract/id";
import type {
	Author,
	HeldRefused,
	ListedPlugin,
	Lock,
	LockedSource,
	LockRefusal,
	Place,
	Review,
	SourceChanged,
	SourceKind,
	SourceReviewed,
	SourceRow,
	SourcesListed,
	StoreCaps,
} from "@nyaaai/contract/shapes/sources";
import { PathLocks } from "@nyaaai/process/locks";
import {
	addSource,
	approve,
	isTrusted,
	type Locked,
	pendingOf,
	policyOf,
	removeSource,
	rollBack,
	setAutoUpdate,
	setTrust,
	takeFetch,
} from "./lock";
import { readLockFile, writeLockFile } from "./lockFile";
import { parseSource } from "./parse";
import { review } from "./review";
import { STORE_CAPS, sweepStore } from "./store";
import { checkUpdate, fetchSource, type SourcePorts } from "./update";

////////////////////////////////
//  Interfaces & Types

export interface HeldPorts extends SourcePorts {
	/** The lock's file. Its folder is there. */
	lockFile: string;
	ids: Ids;
	caps?: StoreCaps;
}

/** What a change came to, and the lock to store when it made one. */
interface Change<T> {
	lock?: Lock;
	answer: T | HeldRefused;
}

/** Where a new source's files are. A listed plugin has the marketplace source that lists it, and its name there. */
interface Placed {
	place: Place;
	from?: string;
	name?: string;
	skills?: string[];
}

////////////////////////////////
//  Constants

/** The most folders of a store a sweep looks at. */
const SWEEP_FOLDERS = 10_000;

const locks = new PathLocks();

////////////////////////////////
//  Functions & Helpers

const atLock = (why: LockRefusal): HeldRefused => ({ ok: false, step: "lock", why });

const capsOf = (ports: HeldPorts): StoreCaps => ports.caps ?? STORE_CAPS;

const rowOf = (lock: Lock, source: LockedSource): SourceRow => {
	const { id, what, name, place, from, current } = source;
	const pending = pendingOf(source)?.hash;
	return {
		id,
		what,
		name,
		place,
		...(from === undefined ? {} : { from }),
		...(current === undefined ? {} : { current }),
		...(pending === undefined ? {} : { pending }),
		trusted: isTrusted(lock, source),
		policy: policyOf(lock, source),
	};
};

const listed = (lock: Lock): SourcesListed => ({
	ok: true,
	sources: lock.sources.map((source) => rowOf(lock, source)),
	trusted: lock.trusted,
});

/** One source of the next lock, or why there is none. */
function changedSource(next: Locked, id: string): Change<SourceChanged> {
	const source = typeof next === "string" ? undefined : next.sources.find((held) => held.id === id);
	if (typeof next === "string" || source === undefined) {
		return { answer: atLock(typeof next === "string" ? next : "missing") };
	}
	return { lock: next, answer: { ok: true, source: rowOf(next, source) } };
}

/**
 * Runs a change with no other on the same lock: reads it, stores the next one, then removes what no source holds.
 * A fetch that ends refused leaves nothing in the store.
 */
function alone<T>(ports: HeldPorts, change: (lock: Lock) => Promise<Change<T>> | Change<T>): Promise<T | HeldRefused> {
	return locks.hold([ports.lockFile], async () => {
		const lock = await readLockFile(ports.lockFile);
		if (lock === "invalid") return atLock("invalid");
		const { lock: next, answer } = await change(lock);
		if (next !== undefined) await writeLockFile(ports.lockFile, next);
		const kept = (next ?? lock).sources.flatMap((source) => source.held.map((held) => held.hash));
		await sweepStore(ports.store, new Set(kept), SWEEP_FOLDERS);
		return answer;
	});
}

/** A place's last part, for a source whose files name it nowhere. */
function lastPart(place: Place): string {
	const text = place.kind === "local" ? place.path.replaceAll("\\", "/") : `${place.repo}/${place.path ?? ""}`;
	return (
		text
			.split("/")
			.filter((part) => part !== "")
			.pop() ?? place.kind
	);
}

const nameIn = (read: Review): string | undefined =>
	read.marketplace?.name ?? read.plugin?.name ?? (read.what === "skill" ? read.skills[0]?.name : undefined);

/** Where a marketplace in use lists a plugin. */
async function listedPlace(ports: HeldPorts, lock: Lock, wanted: ListedPlugin): Promise<Placed | HeldRefused> {
	const market = lock.sources.find((source) => source.what === "marketplace" && source.name === wanted.marketplace);
	if (market === undefined) return { ok: false, step: "listed", why: "noMarketplace" };
	if (market.current === undefined) return { ok: false, step: "listed", why: "notApproved" };
	const read = await review(ports.store, market.current, "marketplace", market.place, market.name, capsOf(ports));
	if (!read.ok) return { ok: false, step: "review", why: read.why };
	const plugin = read.review.marketplace?.plugins.find((held) => held.name === wanted.plugin);
	if (plugin === undefined) return { ok: false, step: "listed", why: "notListed" };
	if (plugin.place === undefined) return { ok: false, step: "listed", why: "noPlace" };
	const { place, skills } = plugin;
	return { place, from: market.id, name: plugin.name, ...(skills === undefined ? {} : { skills }) };
}

/**
 * Adds what a pasted string names: fetches it, names it by its own files, and takes it as a later fetch is taken.
 * So a local folder's content, or a trusted author's, is in use at once; any other waits for `approveHeld`.
 * `as`: the kind a place must be. A `plugin@marketplace` name is placed by that marketplace's listing in use.
 */
export function addPasted(ports: HeldPorts, text: string, as?: SourceKind): Promise<SourceReviewed | HeldRefused> {
	return alone(ports, async (lock): Promise<Change<SourceReviewed>> => {
		const pasted = parseSource(text);
		if (pasted.kind === "refused") return { answer: { ok: false, step: "paste", why: pasted.reason } };
		const placed =
			pasted.kind === "place" ? { place: pasted.place } : await listedPlace(ports, lock, pasted.listed);
		if ("ok" in placed) return { answer: placed };
		const { place, from, skills } = placed;
		const caps = capsOf(ports);
		const fetched = await fetchSource(ports, place, from === undefined ? as : "plugin", caps, skills);
		if (!fetched.ok) return { answer: { ...fetched, step: "fetch" } };
		const { what, hash, sha } = fetched;
		const read = await review(ports.store, hash, what, place, lastPart(place), caps);
		if (!read.ok) return { answer: { ok: false, step: "review", why: read.why } };
		const id = ports.ids.newId();
		const name = placed.name ?? nameIn(read.review) ?? lastPart(place);
		const listing = { ...(from === undefined ? {} : { from }), ...(skills === undefined ? {} : { skills }) };
		const added = addSource(lock, { id, what, name, place, ...listing });
		if (typeof added === "string") return { answer: atLock(added) };
		const content = { hash, ...(sha === undefined ? {} : { sha }), fetchedMs: ports.clock.nowMs() };
		const taken = takeFetch(added, id, content);
		if (typeof taken === "string") return { answer: atLock(taken) };
		const made = changedSource(taken.lock, id);
		if (!made.answer.ok) return { answer: made.answer };
		return { lock: taken.lock, answer: { ...made.answer, review: read.review, took: taken.took } };
	});
}

/** A held source's content as its approver reads it: the named hash, else the one that waits, else the one in use. */
export async function reviewHeld(ports: HeldPorts, id: string, hash?: string): Promise<SourceReviewed | HeldRefused> {
	const lock = await readLockFile(ports.lockFile);
	if (lock === "invalid") return atLock("invalid");
	const source = lock.sources.find((held) => held.id === id);
	if (source === undefined) return atLock("missing");
	const wanted = hash ?? pendingOf(source)?.hash ?? source.current;
	if (wanted === undefined || !source.held.some((held) => held.hash === wanted)) return atLock("unknownHash");
	const read = await review(ports.store, wanted, source.what, source.place, source.name, capsOf(ports));
	if (!read.ok) return { ok: false, step: "review", why: read.why };
	return { ok: true, source: rowOf(lock, source), review: read.review };
}

/** Puts a held hash in use. */
export function approveHeld(ports: HeldPorts, id: string, hash: string): Promise<SourceChanged | HeldRefused> {
	return alone(ports, (lock) => changedSource(approve(lock, id, hash), id));
}

/** Back, or forward, to a hash approved before. */
export function rollBackHeld(ports: HeldPorts, id: string, hash: string): Promise<SourceChanged | HeldRefused> {
	return alone(ports, (lock) => changedSource(rollBack(lock, id, hash), id));
}

export function autoUpdateHeld(ports: HeldPorts, id: string, on: boolean): Promise<SourceChanged | HeldRefused> {
	return alone(ports, (lock) => changedSource(setAutoUpdate(lock, id, on), id));
}

/** Fetches a held source again and takes what came by its update policy. */
export function updateHeld(ports: HeldPorts, id: string): Promise<SourceChanged | HeldRefused> {
	return alone(ports, async (lock): Promise<Change<SourceChanged>> => {
		if (!lock.sources.some((held) => held.id === id)) return { answer: atLock("missing") };
		const checked = await checkUpdate(ports, lock, id, capsOf(ports));
		if (!checked.ok) return { answer: { ...checked, step: "fetch" } };
		const made = changedSource(checked.lock, id);
		return made.answer.ok ? { ...made, answer: { ...made.answer, took: checked.took } } : made;
	});
}

/** Trusts an author, or stops. Every source of theirs then applies what it fetches. */
export function trustHeld(ports: HeldPorts, author: Author, on: boolean): Promise<SourcesListed | HeldRefused> {
	return alone(ports, (lock): Change<SourcesListed> => {
		const next = setTrust(lock, author, on);
		return typeof next === "string" ? { answer: atLock(next) } : { lock: next, answer: listed(next) };
	});
}

/** Removes a source, with what a marketplace listed and the trust given to it. Its content leaves the store. */
export function removeHeld(ports: HeldPorts, id: string): Promise<SourcesListed | HeldRefused> {
	return alone(ports, (lock): Change<SourcesListed> => {
		if (!lock.sources.some((held) => held.id === id)) return { answer: atLock("missing") };
		const next = removeSource(lock, id);
		return { lock: next, answer: listed(next) };
	});
}

export async function listHeld(ports: Pick<HeldPorts, "lockFile">): Promise<SourcesListed | HeldRefused> {
	const lock = await readLockFile(ports.lockFile);
	return lock === "invalid" ? atLock("invalid") : listed(lock);
}
