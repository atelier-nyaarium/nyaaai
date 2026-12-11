// Sources of skills, and the lock that pins them.

import { shapeSet, z } from "../shape";

////////////////////////////////
//  Shapes

const name = z.string().min(1);

/** Where a source's files are. */
export const Place = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("local"), path: z.string().min(1) }),
	z.object({
		kind: z.literal("github"),
		owner: name,
		repo: name,
		/** A branch or tag. None: the default branch. */
		ref: name.exactOptional(),
		/** A commit. Wins over `ref`. */
		sha: name.exactOptional(),
		/** A folder inside the repository, `/` between parts. */
		path: name.exactOptional(),
	}),
]);
export type Place = z.infer<typeof Place>;

/** Why a pasted string or a listed entry names no place. */
export const PlaceRefusal = z.enum([
	"empty",
	/** A URL or remote that is not GitHub's. */
	"otherHost",
	/** GitHub's, but no repository. */
	"noRepository",
	/** A path that leaves its root. */
	"outside",
	/** A kind of source not fetched: `npm`, `archive`, `command`, a bare URL. */
	"unsupported",
	"malformed",
]);
export type PlaceRefusal = z.infer<typeof PlaceRefusal>;

/** A plugin by name from a marketplace already added. */
export const ListedPlugin = z.object({ plugin: name, marketplace: name });
export type ListedPlugin = z.infer<typeof ListedPlugin>;

/** What a pasted string names. */
export const Pasted = z.discriminatedUnion("kind", [
	z.object({ kind: z.literal("place"), place: Place }),
	z.object({ kind: z.literal("listed"), listed: ListedPlugin }),
	z.object({ kind: z.literal("refused"), reason: PlaceRefusal }),
]);
export type Pasted = z.infer<typeof Pasted>;

export const SourceKind = z.enum(["marketplace", "plugin", "skill"]);
export type SourceKind = z.infer<typeof SourceKind>;

/** One plugin a marketplace lists. */
export const MarketPlugin = z.object({
	name,
	description: z.string().exactOptional(),
	place: Place.exactOptional(),
	/** Why it has no place. */
	refused: PlaceRefusal.exactOptional(),
});
export type MarketPlugin = z.infer<typeof MarketPlugin>;

export const Marketplace = z.object({
	name,
	owner: z.string(),
	description: z.string().exactOptional(),
	plugins: z.array(MarketPlugin),
});
export type Marketplace = z.infer<typeof Marketplace>;

export const PluginManifest = z.object({
	name,
	version: z.string().exactOptional(),
	description: z.string().exactOptional(),
	author: z.string().exactOptional(),
});
export type PluginManifest = z.infer<typeof PluginManifest>;

/** A skill's front matter. */
export const SkillHeader = z.object({
	name: z.string().exactOptional(),
	description: z.string().exactOptional(),
});
export type SkillHeader = z.infer<typeof SkillHeader>;

/** One value of a front matter key. */
export const MatterValue = z.union([z.string(), z.array(z.string())]);
export type MatterValue = z.infer<typeof MatterValue>;

export const FrontMatter = z.object({
	fields: z.record(z.string(), MatterValue),
	body: z.string(),
});
export type FrontMatter = z.infer<typeof FrontMatter>;

/** Whose word a source is. */
export const Author = z.discriminatedUnion("kind", [
	/** A marketplace source, by its id. */
	z.object({ kind: z.literal("marketplace"), id: name }),
	/** A GitHub owner. */
	z.object({ kind: z.literal("owner"), owner: name }),
]);
export type Author = z.infer<typeof Author>;

/** One content a source held. */
export const HeldContent = z.object({
	/** Of its files. */
	hash: name,
	/** The commit, from GitHub. */
	sha: name.exactOptional(),
	fetchedMs: z.int().min(0),
	approved: z.literal(true).exactOptional(),
});
export type HeldContent = z.infer<typeof HeldContent>;

export const LockedSource = z.object({
	id: name,
	what: SourceKind,
	name,
	place: Place,
	/** The marketplace source that lists it. */
	from: name.exactOptional(),
	autoUpdate: z.literal(true).exactOptional(),
	/** Oldest first. */
	held: z.array(HeldContent),
	/** The hash in use, an approved one. */
	current: name.exactOptional(),
});
export type LockedSource = z.infer<typeof LockedSource>;

export const Lock = z.object({
	version: z.literal(1),
	sources: z.array(LockedSource),
	trusted: z.array(Author),
});
export type Lock = z.infer<typeof Lock>;

/** Why a lock change saved nothing. */
export const LockRefusal = z.enum(["exists", "missing", "unknownHash", "unapproved", "noAuthor", "invalid"]);
export type LockRefusal = z.infer<typeof LockRefusal>;

/** What a new content does. */
export const UpdatePolicy = z.enum(["apply", "offer"]);
export type UpdatePolicy = z.infer<typeof UpdatePolicy>;

/** What a fetch came to. `current`: nothing new. `offered`: held, and waits for approval. */
export const Took = z.enum(["current", "applied", "offered"]);
export type Took = z.infer<typeof Took>;

/** The most one source's content may be. */
export const StoreCaps = z.object({
	files: z.int().min(0),
	fileBytes: z.int().min(0),
	totalBytes: z.int().min(0),
});
export type StoreCaps = z.infer<typeof StoreCaps>;

/** Why content was not held. `badPath`, `tooLarge` and `unreadable` name the file. */
export const FetchRefusal = z.enum([
	"missing",
	"notSource",
	"empty",
	"tooManyFiles",
	"tooLarge",
	"badPath",
	"unreadable",
	"rateLimited",
	"unauthorized",
	"unreachable",
	"failed",
]);
export type FetchRefusal = z.infer<typeof FetchRefusal>;

export const FetchRefused = z.object({
	ok: z.literal(false),
	why: FetchRefusal,
	file: z.string().exactOptional(),
});
export type FetchRefused = z.infer<typeof FetchRefused>;

/** Content held under its hash. */
export const FetchedSource = z.object({
	ok: z.literal(true),
	what: SourceKind,
	hash: z.string(),
	/** Sorted. */
	files: z.array(z.string()),
	/** The commit read, where there is one. */
	sha: z.string().exactOptional(),
});
export type FetchedSource = z.infer<typeof FetchedSource>;

export const SkillReview = z.object({
	/** Its folder under `skills`; empty for a source that is one skill. */
	folder: z.string(),
	/** Its header's name, or its folder's. */
	name: z.string(),
	description: z.string().exactOptional(),
	/** Under the skill's folder, sorted. */
	files: z.array(z.string()),
	/** Each command its text asks to be run as it loads. Shown, never run. */
	commands: z.array(z.string()),
	/** Its header could not be read: it will not load. */
	unreadable: z.literal(true).exactOptional(),
});
export type SkillReview = z.infer<typeof SkillReview>;

/** What held content would do, for the person who approves it. */
export const Review = z.object({
	what: SourceKind,
	hash: z.string(),
	marketplace: Marketplace.exactOptional(),
	plugin: PluginManifest.exactOptional(),
	skills: z.array(SkillReview),
	/** What a plugin carries that nothing loads, sorted. */
	notLoaded: z.array(z.string()),
});
export type Review = z.infer<typeof Review>;

/** `changed`: the folder no longer hashes to its name. */
export const ReviewRefusal = z.enum(["missing", "changed", "unreadable"]);
export type ReviewRefusal = z.infer<typeof ReviewRefusal>;

/** An approved skill, and where its files are held. */
export const HeldSkill = z.object({
	name,
	description: z.string().exactOptional(),
	/** The held folder. */
	hash: name,
	/** Its own folder in the held one, ending in `/`; empty for a source that is one skill. */
	under: z.string(),
	/** Its other files, under its folder, sorted. */
	files: z.array(z.string()),
});
export type HeldSkill = z.infer<typeof HeldSkill>;

export const LoadSkillInput = z.object({ name, file: name.exactOptional() });
export type LoadSkillInput = z.infer<typeof LoadSkillInput>;

/** The skill's text under its reminder, or a file's text alone. */
export const LoadSkillOutput = z.string();
export type LoadSkillOutput = z.infer<typeof LoadSkillOutput>;

export const sourcesSet = shapeSet("sources", {
	Place,
	PlaceRefusal,
	ListedPlugin,
	Pasted,
	SourceKind,
	MarketPlugin,
	Marketplace,
	PluginManifest,
	SkillHeader,
	MatterValue,
	FrontMatter,
	Author,
	HeldContent,
	LockedSource,
	Lock,
	LockRefusal,
	UpdatePolicy,
	Took,
	StoreCaps,
	FetchRefusal,
	FetchRefused,
	FetchedSource,
	SkillReview,
	Review,
	ReviewRefusal,
	HeldSkill,
	LoadSkillInput,
	LoadSkillOutput,
});
