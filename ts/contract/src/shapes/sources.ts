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
	/** The folders under `skills` it is made of. None: all its place holds. */
	skills: z.array(name).exactOptional(),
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

/** The agent modes a skill joins, and its lines of each one's notice. Each absent when empty. */
const moded = {
	modes: z.array(z.string()).exactOptional(),
	notice: z.array(z.string()).exactOptional(),
};

/** A skill's front matter. */
export const SkillHeader = z.object({
	name: z.string().exactOptional(),
	description: z.string().exactOptional(),
	...moded,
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
	/** The folders under `skills` it holds, as its marketplace lists them. None: all its place holds. */
	skills: z.array(name).exactOptional(),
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
	...moded,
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
	...moded,
	/** The held folder. */
	hash: name,
	/** Its own folder in the held one, ending in `/`; empty for a source that is one skill. */
	under: z.string(),
	/** Its other files, under its folder, sorted. */
	files: z.array(z.string()),
});
export type HeldSkill = z.infer<typeof HeldSkill>;

/** A held source as a list shows it. */
export const SourceRow = z.object({
	id: name,
	what: SourceKind,
	name,
	place: Place,
	/** The marketplace source that lists it. */
	from: name.exactOptional(),
	/** The hash in use. */
	current: name.exactOptional(),
	/** A newer hash that waits for approval. */
	pending: name.exactOptional(),
	/** One of its authors is trusted. */
	trusted: z.boolean(),
	policy: UpdatePolicy,
});
export type SourceRow = z.infer<typeof SourceRow>;

/** Why a `plugin@marketplace` name has no place. `notApproved`: the marketplace's listing is not in use yet. */
export const ListedRefusal = z.enum(["noMarketplace", "notApproved", "notListed", "noPlace"]);
export type ListedRefusal = z.infer<typeof ListedRefusal>;

/** Why a call on the held sources did nothing, by the step that refused. */
export const HeldRefused = z.discriminatedUnion("step", [
	z.object({ ok: z.literal(false), step: z.literal("paste"), why: PlaceRefusal }),
	z.object({ ok: z.literal(false), step: z.literal("listed"), why: ListedRefusal }),
	z.object({ ok: z.literal(false), step: z.literal("fetch"), why: FetchRefusal, file: z.string().exactOptional() }),
	z.object({ ok: z.literal(false), step: z.literal("review"), why: ReviewRefusal }),
	z.object({ ok: z.literal(false), step: z.literal("lock"), why: LockRefusal }),
]);
export type HeldRefused = z.infer<typeof HeldRefused>;

/** A source and what its content would do. `took`: what the fetch came to. */
export const SourceReviewed = z.object({
	ok: z.literal(true),
	source: SourceRow,
	review: Review,
	took: Took.exactOptional(),
});
export type SourceReviewed = z.infer<typeof SourceReviewed>;

export const SourceChanged = z.object({ ok: z.literal(true), source: SourceRow, took: Took.exactOptional() });
export type SourceChanged = z.infer<typeof SourceChanged>;

export const SourcesListed = z.object({ ok: z.literal(true), sources: z.array(SourceRow), trusted: z.array(Author) });
export type SourcesListed = z.infer<typeof SourcesListed>;

export const ReviewedOutcome = z.union([SourceReviewed, HeldRefused]);
export type ReviewedOutcome = z.infer<typeof ReviewedOutcome>;

export const ChangedOutcome = z.union([SourceChanged, HeldRefused]);
export type ChangedOutcome = z.infer<typeof ChangedOutcome>;

export const ListedOutcome = z.union([SourcesListed, HeldRefused]);
export type ListedOutcome = z.infer<typeof ListedOutcome>;

/** The store's folder, made when absent. The lock is `sources.lock.json` in it. */
const store = z.string().min(1);

/** Command `sources.parse`. */
export const ParseCommand = z.object({ text: z.string() });
export type ParseCommand = z.infer<typeof ParseCommand>;

/** Command `sources.add`. */
export const AddCommand = z.object({ store, text: z.string(), as: SourceKind.exactOptional() });
export type AddCommand = z.infer<typeof AddCommand>;

/** Command `sources.review`. */
export const ReviewCommand = z.object({ store, id: name, hash: name.exactOptional() });
export type ReviewCommand = z.infer<typeof ReviewCommand>;

/** Commands `sources.approve` and `sources.rollBack`. */
export const HashCommand = z.object({ store, id: name, hash: name });
export type HashCommand = z.infer<typeof HashCommand>;

/** Command `sources.autoUpdate`. */
export const AutoUpdateCommand = z.object({ store, id: name, on: z.boolean() });
export type AutoUpdateCommand = z.infer<typeof AutoUpdateCommand>;

/** Commands `sources.update` and `sources.remove`. */
export const SourceCommand = z.object({ store, id: name });
export type SourceCommand = z.infer<typeof SourceCommand>;

/** Command `sources.trust`. */
export const TrustCommand = z.object({ store, author: Author, on: z.boolean() });
export type TrustCommand = z.infer<typeof TrustCommand>;

/** Command `sources.list`. */
export const ListCommand = z.object({ store });
export type ListCommand = z.infer<typeof ListCommand>;

export const LoadSkillInput = z.object({ name, file: name.exactOptional() });
export type LoadSkillInput = z.infer<typeof LoadSkillInput>;

/** Where a caller's context last held a loaded skill's text: the tokens after it, and the context's window. */
export const SkillSeen = z.object({ after: z.int().min(0), window: z.int().min(1) });
export type SkillSeen = z.infer<typeof SkillSeen>;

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
	SourceRow,
	ListedRefusal,
	HeldRefused,
	SourceReviewed,
	SourceChanged,
	SourcesListed,
	ReviewedOutcome,
	ChangedOutcome,
	ListedOutcome,
	ParseCommand,
	AddCommand,
	ReviewCommand,
	HashCommand,
	AutoUpdateCommand,
	SourceCommand,
	TrustCommand,
	ListCommand,
	LoadSkillInput,
	LoadSkillOutput,
	SkillSeen,
});
