// Synthetic clone and summary cases.

import { CLI_VERSION, compactedSession, SyntheticSession } from "@nyaaai/testkit/claudeSession";
import type { CaseSource } from "../caseAdapter";
import type { SessionCutSummarizeAboveInput } from "../caseGroups/sessionCut";
import { newerKeys } from "./sessionCut";

////////////////////////////////
//  Constants

const TORN = '{"type":"assistant","uuid":"torn';

/** A CLI summary's own frame. */
const FRAMED = [
	"This session is being continued from a previous conversation.",
	"the new summary",
	"Read the full transcript at: /sessions/new-1.jsonl",
].join("\n\n");

////////////////////////////////
//  Functions & Helpers

const planned = (
	name: string,
	lines: string[],
	targetUuids: string[],
	cliVersion: string = CLI_VERSION,
): CaseSource => ({
	kind: "sessionCut.planClone",
	name,
	input: { source: { lines }, targetUuids, cliVersion },
});

const summarized = (
	name: string,
	lines: string[],
	targetUuid: string,
	compact: Partial<SessionCutSummarizeAboveInput["compact"]>,
): CaseSource => ({
	kind: "sessionCut.summarizeAbove",
	name,
	input: {
		source: { lines },
		targetUuid,
		compact: { rows: [], ok: true, said: "", ...compact },
	} satisfies SessionCutSummarizeAboveInput,
});

/** The rows `/compact` adds. */
function compaction(preserved: string[], summary = FRAMED): string[] {
	const session = new SyntheticSession();
	session.compacts(summary, preserved);
	// Keeps its ids off the source's.
	const rows = session.lines.map((line) => line.replaceAll('"b1"', '"b-new"').replaceAll('"s1"', '"s-new"'));
	session.user("<command-name>/compact</command-name>");
	return [...rows, ...session.lines.slice(rows.length)];
}

/** Never compacted. */
function fresh() {
	const session = new SyntheticSession();
	session.header();
	const first = session.user("first");
	const called = session.calls("f1");
	const answered = session.answers("f1");
	const end = session.says("done");
	session.lastPrompt(end);
	session.requestLog("ghost");
	const second = session.user("second");
	session.says("answered");
	return { lines: session.lines, first, called, answered, end, second };
}

////////////////////////////////
//  Cases

function cloneCases(): CaseSource[] {
	const once = compactedSession();
	const { lines } = once.session;
	const never = fresh();

	const twice = compactedSession();
	const kept = twice.session.user("kept again");
	twice.session.compacts("what stood later", [kept]);
	const next = twice.session.user("right after the compaction");
	twice.session.says("answered");
	const last = twice.session.user("last");

	const again = new SyntheticSession();
	again.user("dropped");
	const held = [again.user("kept twice"), again.says("kept twice too")];
	again.compacts("what stood", held);
	held.push(again.user("between"), again.says("answered"));
	again.compacts("what stood later", held);
	again.user("after both");
	again.says("answered too");
	const afterBoth = again.user("last");

	const open = new SyntheticSession();
	open.user("one");
	open.calls("pending");
	const typed = open.user("typed before the answer");
	open.answers("pending");

	const missing = new SyntheticSession();
	missing.compacts("s", ["gone"]);
	missing.user("a");
	const after = missing.user("b");

	const torn = [...never.lines];
	torn.splice(
		torn.findIndex((line) => line.includes(`"uuid":"${never.end}"`)),
		0,
		TORN,
	);

	return [
		planned("never-compacted", never.lines, [never.second, never.first, "nowhere", never.end]),
		planned("compacted-once", lines, [once.third, once.second, once.midTurn, "u1"]),
		planned("compacted-twice", twice.session.lines, [last, next]),
		planned("kept-by-two-compactions", again.lines, [afterBoth]),
		planned("newer-boundary-keys", newerKeys(lines), [once.third]),
		planned(
			"unknown-boundary-key",
			newerKeys(lines).map((line) => line.replace("dataFlowOn", "surprise")),
			[once.third],
		),
		planned("installed-cli-unproven", lines, [once.third], "2.2.0"),
		planned("no-rows", [], ["u1"]),
		planned("typed-with-a-call-open", open.lines, [typed]),
		planned("preserved-rows-missing", missing.lines, [after]),
		planned("torn-above", torn, [never.second]),
		planned("torn-below", [...never.lines, TORN], [never.second]),
	];
}

function summaryCases(): CaseSource[] {
	const once = compactedSession();
	const { lines } = once.session;
	const never = fresh();
	const boundary = compaction([]).slice(0, 1);
	const olderSummary = lines.filter((line) => line.includes('"isCompactSummary":true'));

	const long = new SyntheticSession();
	const image = { type: "image", source: { type: "base64", media_type: "image/png", data: "AAAA" } };
	long.user("dropped");
	long.compacts("the older summary", []);
	const older = (JSON.parse(long.lines.at(-1) as string) as { uuid: string }).uuid;
	const kept = [
		older,
		long.user("read it"),
		long.chain({
			type: "assistant",
			message: {
				role: "assistant",
				content: [{ type: "tool_use", id: "l1", name: "Write", input: { content: "i".repeat(501) } }],
			},
		}),
		long.chain({
			type: "user",
			message: {
				role: "user",
				content: [
					{
						type: "tool_result",
						tool_use_id: "l1",
						content: [{ type: "text", text: "r".repeat(2001) }, image],
					},
					{ type: "text", text: "typed while it worked" },
				],
			},
		}),
		long.says("read"),
		long.chain({ type: "user", message: { role: "user", content: [image] } }),
		long.says("seen"),
	];
	const last = long.user("last");

	return [
		summarized("kept-rows-whole", long.lines, last, { rows: compaction(kept) }),
		summarized("older-summary-after-a-boundary", lines, once.third, { rows: [...boundary, ...olderSummary] }),
		summarized("older-boundary-again", lines, once.third, {
			rows: lines.filter((line) => line.includes('"compact_boundary"')).concat(olderSummary),
		}),
		summarized("kept-row-missing", lines, once.third, { rows: compaction([once.keptA, "nowhere"]) }),
		summarized("never-compacted", never.lines, never.second, { rows: compaction([]), said: "Compacted" }),
		summarized("compacted-before", lines, once.third, { rows: compaction([]) }),
		summarized("kept-rows-follow", never.lines, never.second, {
			rows: compaction([never.first, never.called, never.answered, never.end]),
		}),
		summarized("kept-twice", lines, once.third, { rows: compaction([once.keptA, once.second]) }),
		summarized("nothing-added", lines, once.third, { said: "Not enough messages to compact." }),
		summarized("no-summary", lines, once.third, { rows: compaction([]).slice(0, 1), said: "API Error" }),
		summarized("blank-summary", lines, once.third, { rows: compaction([], " \n") }),
		summarized("failed-run", never.lines, never.second, { ok: false, said: "Usage limit reached" }),
		summarized("failed-after-its-summary", never.lines, never.second, {
			rows: compaction([]),
			ok: false,
			said: "It was stopped.",
		}),
		summarized("run-throws", never.lines, never.second, { error: "no such program" }),
		summarized("refused", never.lines, never.first, {}),
	];
}

export const sessionCloneCases: CaseSource[] = [...cloneCases(), ...summaryCases()];
