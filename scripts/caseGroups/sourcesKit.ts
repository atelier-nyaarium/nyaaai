// Source kinds that hold content: the store, a fetch, a review and an update.

import { mkdirSync } from "node:fs";
import { review, skillCommands } from "@nyaaai/agentic/sources/review";
import { heldPath, hold, type Incoming, STORE_CAPS, sweepStore, treeHash } from "@nyaaai/agentic/sources/store";
import { checkUpdate, fetchSource } from "@nyaaai/agentic/sources/update";
import { base64Decode } from "@nyaaai/contract/base64";
import { z } from "@nyaaai/contract/shape";
import {
	FetchedSource,
	FetchRefused,
	Lock,
	Place,
	Review,
	ReviewRefusal,
	SourceKind,
	StoreCaps,
	Took,
} from "@nyaaai/contract/shapes/sources";
import { HeaderList } from "@nyaaai/contract/shapes/step";
import { asciiLower, utf8Bytes } from "@nyaaai/contract/text";
import { diskFolder, type Folder } from "@nyaaai/process/folder";
import { kind } from "@nyaaai/testkit/caseGroup";
import { fakeScheduler } from "@nyaaai/testkit/scheduler";
import { type ScriptedFetch, scriptedFetch } from "@nyaaai/testkit/scriptedFetch";
import { dumped, plant, TreeEntry } from "@nyaaai/testkit/tree";

////////////////////////////////
//  Shapes

/** A file's bytes: `text`, else `base64`. */
const GivenFile = z.object({
	path: z.string(),
	text: z.string().exactOptional(),
	base64: z.string().exactOptional(),
});

/** One answer of the network, in the order asked. */
const Net = z.object({
	status: z.int(),
	headers: HeaderList.exactOptional(),
	text: z.string().exactOptional(),
	base64: z.string().exactOptional(),
	/** `closed` by default. */
	end: z.enum(["closed", "dropped", "refused"]).exactOptional(),
});

/** A request made: where, what it accepts, and whether it carried the token. */
const Asked = z.object({ url: z.string(), accept: z.string(), token: z.boolean() });

/** Where a fetch reads from: a local place's folder, absent for none there, and the network's answers. */
const from = {
	folder: z.array(TreeEntry).exactOptional(),
	net: z.array(Net).exactOptional(),
	token: z.string().exactOptional(),
	/** What the store holds before. */
	store: z.array(TreeEntry).exactOptional(),
	caps: StoreCaps.exactOptional(),
};

const From = z.object(from);
type From = z.infer<typeof From>;

////////////////////////////////
//  Constants

const STORE = "store";
const SOURCE = "source";
const TEMP = ".incoming";

////////////////////////////////
//  Functions & Helpers

function bytesOf(file: z.infer<typeof GivenFile> | z.infer<typeof Net>): Uint8Array {
	if (file.text !== undefined) return utf8Bytes(file.text);
	const bytes = file.base64 === undefined ? new Uint8Array() : base64Decode(file.base64);
	if (bytes === undefined) throw new Error("not base64");
	return bytes;
}

async function storeOf(root: string, tree: TreeEntry[] = []): Promise<Folder> {
	mkdirSync(`${root}/${STORE}`, { recursive: true });
	plant(`${root}/${STORE}`, tree);
	return diskFolder(`${root}/${STORE}`);
}

async function* arriving(
	files: readonly z.infer<typeof GivenFile>[],
	ends: z.infer<typeof FetchRefused> | undefined,
): AsyncIterable<Incoming> {
	for (const file of files) yield { path: file.path, bytes: bytesOf(file) };
	if (ends !== undefined) yield ends;
}

function networkOf(net: readonly z.infer<typeof Net>[]): ScriptedFetch {
	return scriptedFetch(
		net.map((held) => ({
			status: held.status,
			headers: held.headers ?? [],
			chunks: [{ bytes: bytesOf(held) }],
			...(held.end === undefined ? {} : { end: held.end }),
		})),
		fakeScheduler(),
	);
}

const headerIn = (headers: HeaderList, name: string): string | undefined =>
	headers.find(([held]) => asciiLower(held) === name)?.[1];

/** The ports of a fetch over what a case gives, and what it asked of the network. */
async function portsOf(context: { tmp(): string }, given: From) {
	const root = context.tmp();
	const store = await storeOf(root, given.store);
	if (given.folder !== undefined) {
		mkdirSync(`${root}/${SOURCE}`, { recursive: true });
		plant(`${root}/${SOURCE}`, given.folder);
	}
	const played = networkOf(given.net ?? []);
	const { token } = given;
	const ports = {
		store,
		temp: () => TEMP,
		open: async () => (given.folder === undefined ? undefined : diskFolder(`${root}/${SOURCE}`)),
		fetch: played.fetch,
		userAgent: "cases/1.0",
		...(token === undefined ? {} : { token: async () => token }),
	};
	const asked = () =>
		played.requests.map(({ url, headers }) => ({
			url,
			accept: headerIn(headers, "accept") ?? "",
			token: headerIn(headers, "authorization") !== undefined,
		}));
	return { ports, asked, held: () => dumped(`${root}/${STORE}`), caps: given.caps ?? STORE_CAPS };
}

////////////////////////////////
//  Kinds

export const storeKinds = {
	/** The paths a source may hold, of those given. */
	heldPath: kind(z.object({ paths: z.array(z.string()) }), z.object({ held: z.array(z.string()) }), (input) => ({
		held: input.paths.filter(heldPath),
	})),
	treeHash: kind(
		z.object({ files: z.array(z.object({ path: z.string(), hash: z.string() })) }),
		z.object({ hash: z.string() }),
		(input) => ({ hash: treeHash(new Map(input.files.map(({ path, hash }) => [path, hash]))) }),
	),
	/** Files held under their hash, and the store after. `ends` is a refusal after the files. */
	hold: kind(
		z.object({
			files: z.array(GivenFile),
			ends: FetchRefused.exactOptional(),
			store: z.array(TreeEntry).exactOptional(),
			caps: StoreCaps.exactOptional(),
		}),
		z.object({
			held: z.union([
				z.object({ ok: z.literal(true), hash: z.string(), files: z.array(z.string()) }),
				FetchRefused,
			]),
			store: z.array(TreeEntry),
		}),
		async (input, context) => {
			const root = context.tmp();
			const store = await storeOf(root, input.store);
			const held = await hold(store, TEMP, arriving(input.files, input.ends), input.caps ?? STORE_CAPS);
			return { held, store: dumped(`${root}/${STORE}`) };
		},
		{ context: true },
	),
	/** The store after every folder not kept is removed. */
	sweep: kind(
		z.object({ store: z.array(TreeEntry), kept: z.array(z.string()) }),
		z.object({ store: z.array(TreeEntry) }),
		async (input, context) => {
			const root = context.tmp();
			await sweepStore(await storeOf(root, input.store), new Set(input.kept), 1000);
			return { store: dumped(`${root}/${STORE}`) };
		},
		{ context: true },
	),
	/** One source fetched from its place. */
	fetch: kind(
		z.object({ place: Place, as: SourceKind.exactOptional(), ...from }),
		z.object({
			fetched: z.union([FetchedSource, FetchRefused]),
			store: z.array(TreeEntry),
			asked: z.array(Asked),
		}),
		async ({ place, as, ...given }, context) => {
			const { ports, asked, held, caps } = await portsOf(context, given);
			const fetched = await fetchSource(ports, place, as, caps);
			return { fetched, store: held(), asked: asked() };
		},
		{ context: true },
	),
	/** A held source fetched again, and what its policy made of it. */
	update: kind(
		z.object({ lock: Lock, id: z.string(), nowMs: z.int().min(0), ...from }),
		z.object({
			checked: z.union([
				z.object({ ok: z.literal(true), hash: z.string(), took: Took, lock: Lock }),
				FetchRefused,
			]),
			store: z.array(TreeEntry),
			asked: z.array(Asked),
		}),
		async ({ lock, id, nowMs, ...given }, context) => {
			const { ports, asked, held, caps } = await portsOf(context, given);
			const checked = await checkUpdate({ ...ports, clock: { nowMs: () => nowMs } }, lock, id, caps);
			return { checked, store: held(), asked: asked() };
		},
		{ context: true },
	),
	/** Files held, then read for review. `after` changes the held folder first; `gone` removes it. */
	review: kind(
		z.object({
			files: z.array(GivenFile),
			what: SourceKind,
			at: Place,
			name: z.string(),
			after: z.array(TreeEntry).exactOptional(),
			gone: z.literal(true).exactOptional(),
		}),
		z.object({
			reviewed: z.union([
				z.object({ ok: z.literal(true), review: Review }),
				z.object({ ok: z.literal(false), why: ReviewRefusal }),
			]),
		}),
		async (input, context) => {
			const root = context.tmp();
			const store = await storeOf(root);
			const held = await hold(store, TEMP, arriving(input.files, undefined));
			if (!held.ok) throw new Error(`the case's files are not held: ${held.why}`);
			if (input.after !== undefined) plant(`${root}/${STORE}/${held.hash}`, input.after);
			if (input.gone) await store.removeTree(held.hash);
			return { reviewed: await review(store, held.hash, input.what, input.at, input.name) };
		},
		{ context: true },
	),
	/** The commands a skill's text asks to be run. */
	commands: kind(z.object({ text: z.string() }), z.object({ commands: z.array(z.string()) }), (input) => ({
		commands: skillCommands(input.text),
	})),
};
