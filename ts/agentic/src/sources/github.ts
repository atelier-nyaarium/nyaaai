// A GitHub repository's files, read at one commit with no clone.

import { BUDGETS, BudgetExceeded, type Fetch } from "@nyaaai/contract/fetch";
import { headerOf } from "@nyaaai/contract/headers";
import { parseJson } from "@nyaaai/contract/json";
import type { FetchRefused, Place, SourceKind, StoreCaps } from "@nyaaai/contract/shapes/sources";
import type { Budget, HeaderList } from "@nyaaai/contract/shapes/step";
import { encodePathSegment, strictUtf8, trimText } from "@nyaaai/contract/text";
import { parseUrl } from "@nyaaai/contract/url";
import { type Fields, fieldOf, fieldsOf, textField } from "../kinds/readers";
import { type Fetched, fetchFrom, type ListedFiles, type Reader, type ReadFile, type StorePorts } from "./fetch";
import { isSha } from "./parse";
import { leftOut, refusal, STORE_CAPS } from "./store";

////////////////////////////////
//  Interfaces & Types

export type GitHubPlace = Extract<Place, { kind: "github" }>;

export interface GitHubPorts {
	fetch: Fetch;
	/** The consumer's `name/version`. */
	userAgent: string;
	/** A token for GitHub, when the host holds one. */
	token?: () => Promise<string | undefined>;
	signal?: AbortSignal;
	/** Each request's; default the `source` preset. */
	budget?: Budget;
}

type Got = { ok: true; bytes: Uint8Array } | FetchRefused;

/** A tree's files under it, or its child trees by name. */
interface Tree {
	files: string[];
	trees: Map<string, string>;
	truncated: boolean;
}

////////////////////////////////
//  Constants

const API = "https://api.github.com";

const RAW = "https://raw.githubusercontent.com";

/** Hosts a request, or a redirect of one, may go to. */
const HOSTS = ["api.github.com", "raw.githubusercontent.com"];

const REDIRECTS = [301, 302, 307, 308];

const MAX_REDIRECTS = 3;

const MIB = 1024 * 1024;

/** The most an answer of the API is read. */
const API_BYTES = 16 * MIB;

const SHA_BYTES = 64;

const JSON_KIND = "application/vnd.github+json";

/** Answers a commit's hash alone. */
const SHA_KIND = "application/vnd.github.sha";

const API_VERSION = "2022-11-28";

/** A link, by its mode in a tree. */
const LINK_MODE = "120000";

const NEVER = new AbortController().signal;

////////////////////////////////
//  Functions & Helpers

const encoded = (path: string): string => path.split("/").map(encodePathSegment).join("/");

/** A URL keeps it as written: no part is empty, `.` or `..`. */
const isPlain = (path: string): boolean =>
	path.split("/").every((part) => part !== "" && part !== "." && part !== "..");

/** A refused request by its status. A spent rate limit answers 403 or 429. */
function refusedBy(status: number, headers: HeaderList): FetchRefused {
	if (status === 404) return refusal("missing");
	const spent = headerOf(headers, "x-ratelimit-remaining") === "0" || headerOf(headers, "retry-after") !== undefined;
	if (status === 429 || (status === 403 && spent)) return refusal("rateLimited");
	return refusal(status === 401 || status === 403 ? "unauthorized" : "unreachable");
}

/** Where a redirect leads, if to a host of `HOSTS` over https. */
function redirected(headers: HeaderList): string | undefined {
	const to = headerOf(headers, "location");
	const parts = to === undefined ? undefined : parseUrl(to);
	return parts !== undefined && parts.scheme === "https" && HOSTS.includes(parts.host) && parts.port === ""
		? to
		: undefined;
}

async function bodyOf(chunks: AsyncIterable<Uint8Array>, maxBytes: number): Promise<Uint8Array | undefined> {
	const parts: Uint8Array[] = [];
	let size = 0;
	for await (const chunk of chunks) {
		size += chunk.byteLength;
		if (size > maxBytes) return undefined;
		parts.push(chunk);
	}
	const bytes = new Uint8Array(size);
	let at = 0;
	for (const part of parts) {
		bytes.set(part, at);
		at += part.byteLength;
	}
	return bytes;
}

/** One file or answer. The token goes only to a host of `HOSTS`. Rejects when the caller stops it. */
async function get(ports: GitHubPorts, url: string, accept: string, maxBytes: number): Promise<Got> {
	const signal = ports.signal ?? NEVER;
	const token = await ports.token?.();
	const headers: HeaderList = [
		["Accept", accept],
		["User-Agent", ports.userAgent],
		["X-GitHub-Api-Version", API_VERSION],
		...(token === undefined ? [] : [["Authorization", `Bearer ${token}`] as [string, string]]),
	];
	let at = url;
	try {
		for (let hop = 0; hop <= MAX_REDIRECTS; hop++) {
			const budget = ports.budget ?? BUDGETS.source;
			const response = await ports.fetch({ method: "GET", url: at, headers, budget }, signal);
			if (REDIRECTS.includes(response.status)) {
				await response.chunks[Symbol.asyncIterator]().return?.();
				const to = redirected(response.headers);
				if (to === undefined) return refusal("unreachable");
				at = to;
				continue;
			}
			if (response.status !== 200) {
				await response.chunks[Symbol.asyncIterator]().return?.();
				return refusedBy(response.status, response.headers);
			}
			const bytes = await bodyOf(response.chunks, maxBytes);
			return bytes === undefined ? refusal("tooLarge") : { ok: true, bytes };
		}
		return refusal("unreachable");
	} catch (error) {
		if (signal.aborted) throw error;
		return refusal(error instanceof BudgetExceeded && error.bound === "bytes" ? "tooLarge" : "unreachable");
	}
}

/** The commit a place names: its `sha`, or what its `ref` or the default branch is at now. */
async function commitOf(ports: GitHubPorts, place: GitHubPlace, repo: string): Promise<string | FetchRefused> {
	if (place.sha !== undefined) return isSha(place.sha) ? place.sha : refusal("missing");
	const got = await get(ports, `${API}/repos/${repo}/commits/${encoded(place.ref ?? "HEAD")}`, SHA_KIND, SHA_BYTES);
	if (!got.ok) return got;
	const sha = trimText(strictUtf8(got.bytes) ?? "");
	return isSha(sha) ? sha : refusal("unreachable");
}

function treeOf(file: Fields): Tree | undefined {
	const listed = fieldOf(file, "tree");
	if (!Array.isArray(listed)) return undefined;
	const tree: Tree = { files: [], trees: new Map(), truncated: fieldOf(file, "truncated") === true };
	for (const item of listed) {
		const entry = fieldsOf(item);
		const path = entry === undefined ? null : textField(entry, "path");
		if (entry === undefined || path === null) return undefined;
		const type = textField(entry, "type");
		const sha = textField(entry, "sha");
		if (type === "tree" && sha !== null) tree.trees.set(path, sha);
		else if (type === "blob" && textField(entry, "mode") !== LINK_MODE) tree.files.push(path);
	}
	return tree;
}

async function readTree(ports: GitHubPorts, repo: string, sha: string, deep: boolean): Promise<Tree | FetchRefused> {
	const got = await get(
		ports,
		`${API}/repos/${repo}/git/trees/${sha}${deep ? "?recursive=1" : ""}`,
		JSON_KIND,
		API_BYTES,
	);
	if (!got.ok) return got;
	const file = fieldsOf(parseJson(strictUtf8(got.bytes) ?? ""));
	return (file === undefined ? undefined : treeOf(file)) ?? refusal("unreachable");
}

/**
 * Every file under a place's folder. One request, where the whole repository's tree comes untruncated.
 * Where it does not, the folder's own tree is found a level at a time and read alone.
 */
async function filesOf(
	ports: GitHubPorts,
	repo: string,
	sha: string,
	folder: string,
	max: number,
): Promise<ListedFiles> {
	const whole = await readTree(ports, repo, sha, true);
	if ("why" in whole) return whole;
	let [tree, under] = [whole, folder === "" ? "" : `${folder}/`];
	if (whole.truncated && folder !== "") {
		let at = sha;
		for (const part of folder.split("/")) {
			const level = await readTree(ports, repo, at, false);
			if ("why" in level) return level;
			const next = level.trees.get(part);
			if (next === undefined) return refusal("missing");
			at = next;
		}
		const own = await readTree(ports, repo, at, true);
		if ("why" in own) return own;
		[tree, under] = [own, ""];
	}
	if (tree.truncated) return refusal("tooManyFiles");
	const files = tree.files
		.filter((path) => path.startsWith(under))
		.map((path) => path.slice(under.length))
		.filter((path) => !leftOut(path));
	if (under !== "" && files.length === 0) return refusal("missing");
	return files.length > max ? refusal("tooManyFiles") : { ok: true, files };
}

/** Resolves the place's commit, then reads at it. */
export async function gitHubReader(ports: GitHubPorts, place: GitHubPlace): Promise<Reader | FetchRefused> {
	// A part a URL would fold names another repository.
	const named = [place.owner, place.repo, ...[place.ref, place.path].filter((part) => part !== undefined)];
	if (!named.every(isPlain)) return refusal("missing");
	const repo = `${encodePathSegment(place.owner)}/${encodePathSegment(place.repo)}`;
	const sha = await commitOf(ports, place, repo);
	if (typeof sha !== "string") return sha;
	const folder = place.path ?? "";
	const root = `${RAW}/${repo}/${sha}/${folder === "" ? "" : `${encoded(folder)}/`}`;
	return {
		sha,
		read: async (path, maxBytes): Promise<ReadFile> => {
			if (!isPlain(path)) return refusal("badPath", path);
			const got = await get(ports, `${root}${encoded(path)}`, "*/*", maxBytes);
			return got.ok ? got : refusal(got.why, path);
		},
		list: (max) => filesOf(ports, repo, sha, folder, max),
	};
}

export async function fetchGitHub(
	ports: GitHubPorts & StorePorts,
	place: GitHubPlace,
	as?: SourceKind,
	caps: StoreCaps = STORE_CAPS,
	skills?: readonly string[],
): Promise<Fetched> {
	const reader = await gitHubReader(ports, place);
	return "why" in reader ? reader : fetchFrom(reader, ports, as, caps, skills);
}
