// Changes to the stored lock, each from one lock to the next.

import type {
	Author,
	HeldContent,
	Lock,
	LockedSource,
	LockRefusal,
	Place,
	Took,
	UpdatePolicy,
} from "@nyaaai/contract/shapes/sources";
import { asciiLower } from "@nyaaai/contract/text";

////////////////////////////////
//  Interfaces & Types

/** The next lock, or why there is none. */
export type Locked = Lock | LockRefusal;

/** `current`: the content in use came again. `applied`: it is in use now. `offered`: it waits for approval. */
export interface Taken {
	lock: Lock;
	took: Took;
}

/** What `addSource` takes: a source that holds nothing yet. */
export type NewSource = Pick<LockedSource, "id" | "what" | "name" | "place" | "from" | "skills">;

////////////////////////////////
//  Functions & Helpers

export const emptyLock = (): Lock => ({ version: 1, sources: [], trusted: [] });

const sourceOf = (lock: Lock, id: string): LockedSource | undefined => lock.sources.find((source) => source.id === id);

function samePlace(left: Place, right: Place): boolean {
	if (left.kind === "local" || right.kind === "local") {
		return left.kind === "local" && right.kind === "local" && left.path === right.path;
	}
	return (
		asciiLower(left.owner) === asciiLower(right.owner) &&
		asciiLower(left.repo) === asciiLower(right.repo) &&
		left.ref === right.ref &&
		left.sha === right.sha &&
		left.path === right.path
	);
}

const sameAuthor = (left: Author, right: Author): boolean =>
	left.kind === "marketplace"
		? right.kind === "marketplace" && left.id === right.id
		: right.kind === "owner" && asciiLower(left.owner) === asciiLower(right.owner);

function changed(lock: Lock, id: string, change: (source: LockedSource) => LockedSource | LockRefusal): Locked {
	const held = sourceOf(lock, id);
	if (held === undefined) return "missing";
	const next = change(held);
	if (typeof next === "string") return next;
	return { ...lock, sources: lock.sources.map((source) => (source.id === id ? next : source)) };
}

/** Whether two sources hold the same part of a place. */
const sameSkills = (left: readonly string[] | undefined, right: readonly string[] | undefined): boolean =>
	left === undefined || right === undefined
		? left === right
		: left.every((name) => right.includes(name)) && right.every((name) => left.includes(name));

/**
 * A listed id, or the same part of the same place under the same kind, is refused.
 * `from` names a marketplace source.
 */
export function addSource(lock: Lock, source: NewSource): Locked {
	const taken = lock.sources.some(
		(held) =>
			held.id === source.id ||
			(held.what === source.what &&
				samePlace(held.place, source.place) &&
				sameSkills(held.skills, source.skills)),
	);
	if (taken) return "exists";
	if (source.from !== undefined && sourceOf(lock, source.from)?.what !== "marketplace") return "missing";
	const { id, what, name, place, from, skills } = source;
	const added: LockedSource = {
		id,
		what,
		name,
		place,
		...(from === undefined ? {} : { from }),
		...(skills === undefined ? {} : { skills }),
		held: [],
	};
	return { ...lock, sources: [...lock.sources, added] };
}

/** With what a marketplace listed, and the trust given to it. */
export function removeSource(lock: Lock, id: string): Lock {
	return {
		...lock,
		sources: lock.sources.filter((source) => source.id !== id && source.from !== id),
		trusted: lock.trusted.filter((author) => author.kind !== "marketplace" || author.id !== id),
	};
}

/** The newest content. A hash held before moves there, still approved. */
export function recordFetch(lock: Lock, id: string, content: Omit<HeldContent, "approved">): Locked {
	return changed(lock, id, (source) => {
		const seen = source.held.find((held) => held.hash === content.hash);
		const rest = source.held.filter((held) => held.hash !== content.hash);
		return { ...source, held: [...rest, seen === undefined ? content : { ...seen, ...content }] };
	});
}

/** Approves a held hash and puts it in use. */
export function approve(lock: Lock, id: string, hash: string): Locked {
	return changed(lock, id, (source) => {
		if (!source.held.some((held) => held.hash === hash)) return "unknownHash";
		const held = source.held.map((content) =>
			content.hash === hash ? { ...content, approved: true as const } : content,
		);
		return { ...source, held, current: hash };
	});
}

/** Back, or forward, to a hash approved before. */
export function rollBack(lock: Lock, id: string, hash: string): Locked {
	return changed(lock, id, (source) => {
		const held = source.held.find((content) => content.hash === hash);
		if (held === undefined) return "unknownHash";
		return held.approved === true ? { ...source, current: hash } : "unapproved";
	});
}

/** A local folder has no author, so no setting. */
export function setAutoUpdate(lock: Lock, id: string, on: boolean): Locked {
	return changed(lock, id, (source) => {
		if (source.place.kind === "local") return "noAuthor";
		const { autoUpdate: _, ...rest } = source;
		return on ? { ...rest, autoUpdate: true } : rest;
	});
}

/** A marketplace author names a marketplace source. */
export function setTrust(lock: Lock, author: Author, on: boolean): Locked {
	if (author.kind === "marketplace" && sourceOf(lock, author.id)?.what !== "marketplace") return "missing";
	const others = lock.trusted.filter((held) => !sameAuthor(held, author));
	return { ...lock, trusted: on ? [...others, author] : others };
}

/** Whose word a source is: the marketplace that lists it, and its repository's owner. */
export function authorsOf(source: LockedSource): Author[] {
	const listed = source.what === "marketplace" ? source.id : source.from;
	return [
		...(listed === undefined ? [] : [{ kind: "marketplace" as const, id: listed }]),
		...(source.place.kind === "github" ? [{ kind: "owner" as const, owner: source.place.owner }] : []),
	];
}

export function isTrusted(lock: Lock, source: LockedSource): boolean {
	return authorsOf(source).some((author) => lock.trusted.some((held) => sameAuthor(held, author)));
}

/** A local folder is its person's own. Trust implies auto update. */
export function policyOf(lock: Lock, source: LockedSource): UpdatePolicy {
	if (source.place.kind === "local") return "apply";
	return source.autoUpdate === true || isTrusted(lock, source) ? "apply" : "offer";
}

export function updatePolicy(lock: Lock, id: string): UpdatePolicy | "missing" {
	const source = sourceOf(lock, id);
	return source === undefined ? "missing" : policyOf(lock, source);
}

/**
 * Whether a lock read from outside holds what the changes here keep:
 * ids and held hashes listed once, a hash in use that is held and approved,
 * and a marketplace named by `from` or a trusted author that is one.
 */
export function soundLock(lock: Lock): boolean {
	const markets = new Set(lock.sources.filter((source) => source.what === "marketplace").map((source) => source.id));
	const once = (texts: string[]) => new Set(texts).size === texts.length;
	return (
		once(lock.sources.map((source) => source.id)) &&
		lock.sources.every(
			(source) =>
				once(source.held.map((held) => held.hash)) &&
				(source.current === undefined ||
					source.held.some((held) => held.hash === source.current && held.approved === true)) &&
				(source.from === undefined || markets.has(source.from)),
		) &&
		lock.trusted.every((author) => author.kind !== "marketplace" || markets.has(author.id))
	);
}

/** The newest content, when it is not the one in use. */
export function pendingOf(source: LockedSource): HeldContent | undefined {
	const newest = source.held[source.held.length - 1];
	return newest === undefined || newest.hash === source.current ? undefined : newest;
}

/**
 * Records a later fetch and puts it in use where the policy applies it.
 * A hash approved before and not in use was rolled away from: it is offered, never applied.
 * A local folder's content always applies.
 */
export function takeFetch(lock: Lock, id: string, content: Omit<HeldContent, "approved">): Taken | LockRefusal {
	const source = sourceOf(lock, id);
	const policy = updatePolicy(lock, id);
	if (source === undefined || policy === "missing") return "missing";
	const recorded = recordFetch(lock, id, content);
	if (typeof recorded === "string") return recorded;
	if (content.hash === source.current) return { lock: recorded, took: "current" };
	const left = source.held.some((held) => held.hash === content.hash && held.approved === true);
	if (policy === "offer" || (left && source.place.kind !== "local")) return { lock: recorded, took: "offered" };
	const applied = approve(recorded, id, content.hash);
	return typeof applied === "string" ? applied : { lock: applied, took: "applied" };
}
