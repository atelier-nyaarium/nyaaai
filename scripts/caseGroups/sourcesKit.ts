// Source kinds that hold content: the store, a fetch, a review and an update.

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { loadedSkills, skillSeen } from "@nyaaai/agentic/skills/loaded";
import { agentModes, modeOf, modeTop } from "@nyaaai/agentic/skills/modes";
import { heldSkills, heldText, loadedItems, skillsPack, skillsSection } from "@nyaaai/agentic/skills/pack";
import {
	addPasted,
	approveHeld,
	autoUpdateHeld,
	type HeldPorts,
	listHeld,
	removeHeld,
	reviewHeld,
	rollBackHeld,
	trustHeld,
	updateHeld,
} from "@nyaaai/agentic/sources/held";
import { pendingOf } from "@nyaaai/agentic/sources/lock";
import { lockOf, lockText } from "@nyaaai/agentic/sources/lockFile";
import { review, skillCommands } from "@nyaaai/agentic/sources/review";
import { heldPath, hold, type Incoming, STORE_CAPS, sweepStore, treeHash } from "@nyaaai/agentic/sources/store";
import { checkUpdate, fetchSource } from "@nyaaai/agentic/sources/update";
import { applyEvents } from "@nyaaai/agentic/thread/apply";
import { base64Decode } from "@nyaaai/contract/base64";
import { countedIds } from "@nyaaai/contract/id";
import { compareText } from "@nyaaai/contract/order";
import { z } from "@nyaaai/contract/shape";
import { AgentMode, PromptSection } from "@nyaaai/contract/shapes/conversation";
import { PinnedItem } from "@nyaaai/contract/shapes/reminder";
import {
	Author,
	FetchedSource,
	FetchRefused,
	HeldRefused,
	HeldSkill,
	LoadSkillInput,
	Lock,
	Place,
	Review,
	ReviewRefusal,
	SkillSeen,
	SourceChanged,
	SourceKind,
	SourceReviewed,
	SourcesListed,
	StoreCaps,
	Took,
} from "@nyaaai/contract/shapes/sources";
import { HeaderList } from "@nyaaai/contract/shapes/step";
import { CallEffect } from "@nyaaai/contract/shapes/thread";
import { ThreadEvent } from "@nyaaai/contract/shapes/threadEvent";
import { ToolDescriptor, ToolFailure } from "@nyaaai/contract/shapes/tool";
import { asciiLower, utf8Bytes } from "@nyaaai/contract/text";
import { steppedClock } from "@nyaaai/contract/time";
import { diskFolder, type Folder } from "@nyaaai/process/folder";
import { kind } from "@nyaaai/testkit/caseGroup";
import { fakeScheduler } from "@nyaaai/testkit/scheduler";
import { type ScriptedFetch, scriptedFetch } from "@nyaaai/testkit/scriptedFetch";
import { dumped, plant, TreeEntry } from "@nyaaai/testkit/tree";
import { EMPTY } from "../caseSources/threadKit";
import { packDescriptors } from "./toolHost";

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

/**
 * One call on the held sources. `at` names a hash by its place in the source's held list;
 * with none, an approval names the hash that waits. `plant` replaces a local folder's files.
 */
const HeldCall = z.discriminatedUnion("do", [
	z.object({ do: z.literal("add"), text: z.string(), as: SourceKind.exactOptional() }),
	z.object({ do: z.literal("review"), id: z.string() }),
	z.object({ do: z.literal("approve"), id: z.string(), at: z.int().min(0).exactOptional() }),
	z.object({ do: z.literal("rollBack"), id: z.string(), at: z.int().min(0) }),
	z.object({ do: z.literal("autoUpdate"), id: z.string(), on: z.boolean() }),
	z.object({ do: z.literal("update"), id: z.string() }),
	z.object({ do: z.literal("remove"), id: z.string() }),
	z.object({ do: z.literal("trust"), author: Author, on: z.boolean() }),
	z.object({ do: z.literal("list") }),
	z.object({ do: z.literal("plant"), path: z.string(), tree: z.array(TreeEntry) }),
]);

////////////////////////////////
//  Constants

const STORE = "store";
const SOURCE = "source";
const TEMP = ".incoming";
const HELD_START_MS = 1_794_535_200_000;
/** The window a skill pinned in a case is seen at the end of. */
const PINNED_WINDOW = 100_000;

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
		z.object({
			place: Place,
			as: SourceKind.exactOptional(),
			skills: z.array(z.string()).exactOptional(),
			...from,
		}),
		z.object({
			fetched: z.union([FetchedSource, FetchRefused]),
			store: z.array(TreeEntry),
			asked: z.array(Asked),
		}),
		async ({ place, as, skills, ...given }, context) => {
			const { ports, asked, held, caps } = await portsOf(context, given);
			const fetched = await fetchSource(ports, place, as, caps, skills);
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
	/** A text read as a lock, and that lock's own text. */
	lockOf: kind(
		z.object({ text: z.string() }),
		z.object({ lock: Lock.exactOptional(), text: z.string().exactOptional() }),
		({ text }) => {
			const lock = lockOf(text);
			return lock === undefined ? {} : { lock, text: lockText(lock) };
		},
	),
	/**
	 * Calls on the held sources in order, over local folders by path and the network's answers.
	 * Ids count from `s1`, and each fetch is a second after the last.
	 * `lock` is the lock file's text before; the answer's is its text after, empty for no file.
	 * `store` names what the store holds after.
	 */
	held: kind(
		z.object({
			folders: z.array(z.object({ path: z.string(), tree: z.array(TreeEntry) })).exactOptional(),
			net: z.array(Net).exactOptional(),
			lock: z.string().exactOptional(),
			caps: StoreCaps.exactOptional(),
			calls: z.array(HeldCall),
		}),
		z.object({
			answers: z.array(z.union([SourceReviewed, SourcesListed, SourceChanged, HeldRefused])),
			lock: z.string(),
			store: z.array(z.string()),
			asked: z.array(Asked),
		}),
		async (input, context) => {
			const root = context.tmp();
			const store = await storeOf(root);
			const lockFile = `${root}/lock.json`;
			if (input.lock !== undefined) writeFileSync(lockFile, input.lock);
			const folders = new Map<string, string>();
			const planted = (at: string, tree: TreeEntry[]) => {
				const folder = folders.get(at) ?? `${root}/${SOURCE}${folders.size}`;
				folders.set(at, folder);
				rmSync(folder, { recursive: true, force: true });
				mkdirSync(folder, { recursive: true });
				plant(folder, tree);
			};
			for (const { path, tree } of input.folders ?? []) planted(path, tree);
			const played = networkOf(input.net ?? []);
			const ports: HeldPorts = {
				store,
				temp: () => TEMP,
				open: async (at) => {
					const folder = folders.get(at);
					return folder === undefined ? undefined : diskFolder(folder);
				},
				fetch: played.fetch,
				userAgent: "cases/1.0",
				clock: steppedClock(HELD_START_MS, 1000),
				ids: countedIds("s"),
				lockFile,
				...(input.caps === undefined ? {} : { caps: input.caps }),
			};
			/** A hash a call names by where it stands, since a case cannot know one. */
			const hashOf = async (id: string, at: number | undefined): Promise<string> => {
				const lock = lockOf(existsSync(lockFile) ? readFileSync(lockFile, "utf8") : "");
				const source = lock?.sources.find((held) => held.id === id);
				const held =
					at === undefined ? (source === undefined ? undefined : pendingOf(source)) : source?.held[at];
				return held?.hash ?? "none";
			};
			const answers: (SourceReviewed | SourcesListed | SourceChanged | HeldRefused)[] = [];
			for (const call of input.calls) {
				if (call.do === "plant") planted(call.path, call.tree);
				else if (call.do === "add") answers.push(await addPasted(ports, call.text, call.as));
				else if (call.do === "review") answers.push(await reviewHeld(ports, call.id));
				else if (call.do === "approve")
					answers.push(await approveHeld(ports, call.id, await hashOf(call.id, call.at)));
				else if (call.do === "rollBack")
					answers.push(await rollBackHeld(ports, call.id, await hashOf(call.id, call.at)));
				else if (call.do === "autoUpdate") answers.push(await autoUpdateHeld(ports, call.id, call.on));
				else if (call.do === "update") answers.push(await updateHeld(ports, call.id));
				else if (call.do === "remove") answers.push(await removeHeld(ports, call.id));
				else if (call.do === "trust") answers.push(await trustHeld(ports, call.author, call.on));
				else answers.push(await listHeld(ports));
			}
			return {
				answers,
				lock: existsSync(lockFile) ? readFileSync(lockFile, "utf8") : "",
				store: readdirSync(`${root}/${STORE}`).sort(compareText),
				asked: played.requests.map(({ url, headers }) => ({
					url,
					accept: headerIn(headers, "accept") ?? "",
					token: headerIn(headers, "authorization") !== undefined,
				})),
			};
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
	/** The section that lists skills, and the load tool as a host lists it. */
	skillsListing: kind(
		z.object({ skills: z.array(HeldSkill) }),
		z.object({ section: PromptSection.exactOptional(), descriptors: z.array(ToolDescriptor) }),
		({ skills }) => {
			const section = skillsSection(skills);
			const pack = skillsPack<string>({
				skills: () => skills,
				text: async () => undefined,
				loaded: () => undefined,
				pin: () => {},
			});
			return { ...(section === undefined ? {} : { section }), descriptors: packDescriptors("skills", pack) };
		},
	),
	/** Sources held and approved in order, then the skills a lock of them gives. `unapproved` holds one with no approval. */
	heldSkills: kind(
		z.object({
			sources: z.array(
				z.object({
					name: z.string().min(1),
					what: SourceKind,
					files: z.array(GivenFile),
					unapproved: z.literal(true).exactOptional(),
				}),
			),
		}),
		z.object({ skills: z.array(HeldSkill) }),
		async ({ sources }, context) => {
			const store = await storeOf(context.tmp());
			const locked = [];
			for (const [at, source] of sources.entries()) {
				const held = await hold(store, TEMP, arriving(source.files, undefined));
				if (!held.ok) throw new Error(`the case's files are not held: ${held.why}`);
				locked.push({
					id: `s${at}`,
					what: source.what,
					name: source.name,
					place: { kind: "local" as const, path: `/sources/${source.name}` },
					held: [{ hash: held.hash, fetchedMs: at }],
					...(source.unapproved === true ? {} : { current: held.hash }),
				});
			}
			return { skills: await heldSkills(store, { version: 1, sources: locked, trusted: [] }) };
		},
		{ context: true },
	),
	/** Files held, then one read back by the held folder's hash. `after` changes the held folder first. */
	heldText: kind(
		z.object({ files: z.array(GivenFile), file: z.string(), after: z.array(TreeEntry).exactOptional() }),
		z.object({ text: z.string().exactOptional() }),
		async (input, context) => {
			const root = context.tmp();
			const store = await storeOf(root);
			const held = await hold(store, TEMP, arriving(input.files, undefined));
			if (!held.ok) throw new Error(`the case's files are not held: ${held.why}`);
			if (input.after !== undefined) plant(`${root}/${STORE}/${held.hash}`, input.after);
			const text = await heldText(store, held.hash, input.file);
			return text === undefined ? {} : { text };
		},
		{ context: true },
	),
	/** Calls of `load_skill` in order over given skills and texts, and the items pinned. A pinned skill is seen at the end of the window from then on. */
	loadSkill: kind(
		z.object({
			skills: z.array(HeldSkill),
			/** By `<hash>/<file>`. */
			texts: z.array(z.object({ at: z.string(), text: z.string() })),
			loaded: z.array(z.object({ name: z.string(), seen: SkillSeen })).exactOptional(),
			/** The skills the caller's agent mode keeps. */
			kept: z.array(z.string()).exactOptional(),
			calls: z.array(LoadSkillInput),
		}),
		z.object({
			answers: z.array(
				z.object({
					value: z.string().exactOptional(),
					effect: CallEffect.exactOptional(),
					error: ToolFailure.exactOptional(),
				}),
			),
			pinned: z.array(PinnedItem),
		}),
		async (input) => {
			const loaded = new Map((input.loaded ?? []).map(({ name, seen }) => [name, seen]));
			const pinned: PinnedItem[] = [];
			const { kept } = input;
			const [tool] = skillsPack<string>({
				skills: () => input.skills,
				text: async (hash, file) => input.texts.find(({ at }) => at === `${hash}/${file}`)?.text,
				loaded: (name) => loaded.get(name),
				...(kept === undefined ? {} : { kept: () => kept }),
				pin: (item) => {
					pinned.push(item);
					if (item.skill !== undefined) loaded.set(item.skill, { after: 0, window: PINNED_WINDOW });
				},
			});
			if (tool === undefined) throw new Error("the pack holds no tool");
			const answers = [];
			for (const [at, call] of input.calls.entries()) {
				const ran = await tool.run(call, {
					id: `call-${at}`,
					signal: new AbortController().signal,
					context: "case",
					restores: false,
				});
				answers.push({
					...(ran.ok && typeof ran.value === "string" ? { value: ran.value } : {}),
					...(ran.effect === undefined ? {} : { effect: ran.effect }),
					...(ran.ok ? {} : { error: ran.error }),
				});
			}
			return { answers, pinned };
		},
	),
	/** The skills a record holds loaded, after events on an empty thread, and their items over given skills and texts. */
	loadedSkills: kind(
		z.object({
			events: z.array(ThreadEvent),
			skills: z.array(HeldSkill).exactOptional(),
			/** By `<hash>/<file>`. */
			texts: z.array(z.object({ at: z.string(), text: z.string() })).exactOptional(),
		}),
		z.object({ loaded: z.array(z.string()), items: z.array(PinnedItem) }),
		async ({ events, skills = [], texts = [] }) => {
			const thread = applyEvents(EMPTY, events);
			if (typeof thread === "string") throw new Error(`the case's events are refused: ${thread}`);
			const text = async (hash: string, file: string) => texts.find(({ at }) => at === `${hash}/${file}`)?.text;
			return { loaded: loadedSkills(thread), items: await loadedItems(thread, skills, text) };
		},
	),
	/** The modes given skills name, one mode's parts over given texts, and its top with given loaded items. */
	agentMode: kind(
		z.object({
			name: z.string(),
			skills: z.array(HeldSkill),
			/** By `<hash>/<file>`. */
			texts: z.array(z.object({ at: z.string(), text: z.string() })).exactOptional(),
			loaded: z.array(PinnedItem).exactOptional(),
		}),
		z.object({
			modes: z.array(z.string()),
			mode: AgentMode,
			kept: z.array(PinnedItem),
			skills: z.array(z.string()),
			top: z.array(PinnedItem),
		}),
		async ({ name, skills, texts = [], loaded = [] }) => {
			const text = async (hash: string, file: string) => texts.find(({ at }) => at === `${hash}/${file}`)?.text;
			const parts = await modeOf(name, skills, text);
			return { modes: agentModes(skills), ...parts, top: modeTop(parts.kept, loaded) };
		},
	),
	/** The tokens since a skill's text last appeared, over events on an empty thread. */
	skillSeen: kind(
		z.object({
			events: z.array(ThreadEvent),
			name: z.string(),
			window: z.int().min(1),
		}),
		z.object({ seen: SkillSeen.exactOptional() }),
		({ events, name, window }) => {
			const thread = applyEvents(EMPTY, events);
			if (typeof thread === "string") throw new Error(`the case's events are refused: ${thread}`);
			const held = skillSeen(thread, name, window);
			return held === undefined ? {} : { seen: held };
		},
	),
};
