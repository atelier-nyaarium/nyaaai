// Sources: pasted strings, source files and the lock.

import { frontMatter } from "@nyaaai/agentic/sources/frontMatter";
import {
	addSource,
	approve,
	emptyLock,
	isTrusted,
	type Locked,
	pendingOf,
	recordFetch,
	removeSource,
	rollBack,
	setAutoUpdate,
	setTrust,
	takeFetch,
	updatePolicy,
} from "@nyaaai/agentic/sources/lock";
import {
	holdsKind,
	kindOf,
	parseSource,
	readMarketplace,
	readPlugin,
	readSkill,
	skillFolders,
} from "@nyaaai/agentic/sources/parse";
import { z } from "@nyaaai/contract/shape";
import {
	Author,
	FrontMatter,
	Lock,
	Marketplace,
	Pasted,
	Place,
	PluginManifest,
	SkillHeader,
	SourceKind,
} from "@nyaaai/contract/shapes/sources";
import { caseGroup, casesFor, kind } from "@nyaaai/testkit/caseGroup";
import { sourcesCases } from "../caseSources/sources";
import { storeKinds } from "./sourcesKit";

////////////////////////////////
//  Shapes

/** One per kind: a kind names its input. */
const text = () => z.object({ text: z.string() });

/** One change to the lock, or one question of it. */
const LockStep = z.discriminatedUnion("op", [
	z.object({
		op: z.literal("add"),
		source: z.object({
			id: z.string().min(1),
			what: SourceKind,
			name: z.string().min(1),
			place: Place,
			from: z.string().min(1).exactOptional(),
			skills: z.array(z.string().min(1)).exactOptional(),
		}),
	}),
	z.object({ op: z.literal("remove"), id: z.string() }),
	z.object({
		op: z.literal("fetch"),
		id: z.string(),
		content: z.object({
			hash: z.string().min(1),
			sha: z.string().min(1).exactOptional(),
			fetchedMs: z.int().min(0),
		}),
	}),
	/** A fetch taken by the source's policy. Answers what it came to. */
	z.object({
		op: z.literal("take"),
		id: z.string(),
		content: z.object({
			hash: z.string().min(1),
			sha: z.string().min(1).exactOptional(),
			fetchedMs: z.int().min(0),
		}),
	}),
	z.object({ op: z.literal("approve"), id: z.string(), hash: z.string() }),
	z.object({ op: z.literal("rollBack"), id: z.string(), hash: z.string() }),
	z.object({ op: z.literal("autoUpdate"), id: z.string(), on: z.boolean() }),
	z.object({ op: z.literal("trust"), author: Author, on: z.boolean() }),
	z.object({ op: z.literal("policy"), id: z.string() }),
]);

/** What a step answered: `ok`, a change's refusal, or a policy. */
const LockAnswer = z.string();

////////////////////////////////
//  Group

export const sources = caseGroup("sources", {
	kinds: {
		/** A pasted string to a place. */
		parse: kind(text(), z.object({ pasted: Pasted }), (input) => ({ pasted: parseSource(input.text) })),
		/** A file's front matter and body. */
		frontMatter: kind(text(), z.object({ matter: FrontMatter.exactOptional() }), (input) => {
			const matter = frontMatter(input.text);
			return matter === undefined ? {} : { matter };
		}),
		/** A marketplace file read at a place. */
		marketplace: kind(
			z.object({ text: z.string(), at: Place }),
			z.object({ marketplace: Marketplace.exactOptional() }),
			(input) => {
				const marketplace = readMarketplace(input.text, input.at);
				return marketplace === undefined ? {} : { marketplace };
			},
		),
		plugin: kind(text(), z.object({ plugin: PluginManifest.exactOptional() }), (input) => {
			const plugin = readPlugin(input.text);
			return plugin === undefined ? {} : { plugin };
		}),
		skill: kind(
			text(),
			z.object({ skill: z.object({ header: SkillHeader, body: z.string() }).exactOptional() }),
			(input) => {
				const skill = readSkill(input.text);
				return skill === undefined ? {} : { skill };
			},
		),
		/** What a file list is, and a plugin's skills. */
		kind: kind(
			z.object({ files: z.array(z.string()) }),
			/** `holds`: every kind the files make it. */
			z.object({ kind: SourceKind.exactOptional(), holds: z.array(SourceKind), skills: z.array(z.string()) }),
			(input) => {
				const found = kindOf(input.files);
				return {
					...(found === undefined ? {} : { kind: found }),
					holds: SourceKind.options.filter((what) => holdsKind(input.files, what)),
					skills: skillFolders(input.files),
				};
			},
		),
		/** Changes from an empty lock, a refused one leaving it as it was. */
		lock: kind(
			z.object({ steps: z.array(LockStep) }),
			z.object({
				answers: z.array(LockAnswer),
				lock: Lock,
				/** Per source: trusted, and the hash waiting. */
				sources: z.array(
					z.object({ id: z.string(), trusted: z.boolean(), pending: z.string().exactOptional() }),
				),
			}),
			(input) => {
				let lock = emptyLock();
				const answers: z.infer<typeof LockAnswer>[] = [];
				const took = (next: Locked): void => {
					if (typeof next === "string") {
						answers.push(next);
					} else {
						lock = next;
						answers.push("ok");
					}
				};
				for (const step of input.steps) {
					if (step.op === "add") took(addSource(lock, step.source));
					else if (step.op === "remove") took(removeSource(lock, step.id));
					else if (step.op === "fetch") took(recordFetch(lock, step.id, step.content));
					else if (step.op === "take") {
						const taken = takeFetch(lock, step.id, step.content);
						if (typeof taken !== "string") lock = taken.lock;
						answers.push(typeof taken === "string" ? taken : taken.took);
					} else if (step.op === "approve") took(approve(lock, step.id, step.hash));
					else if (step.op === "rollBack") took(rollBack(lock, step.id, step.hash));
					else if (step.op === "autoUpdate") took(setAutoUpdate(lock, step.id, step.on));
					else if (step.op === "trust") took(setTrust(lock, step.author, step.on));
					else answers.push(updatePolicy(lock, step.id));
				}
				return {
					answers,
					lock,
					sources: lock.sources.map((source) => {
						const pending = pendingOf(source);
						return {
							id: source.id,
							trusted: isTrusted(lock, source),
							...(pending === undefined ? {} : { pending: pending.hash }),
						};
					}),
				};
			},
		),
		...storeKinds,
	},
	sources: casesFor("sources", sourcesCases),
});
