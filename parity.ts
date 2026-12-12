// NyaaAI's own parity project.

import * as adapter from "@nyaaai/adapter/runtime";
import { OCEAN_SCHEMA } from "@nyaaai/agentic/modelTest/prompts";
import { TESTER_DESCRIPTORS } from "@nyaaai/agentic/modelTest/tools";
import { COMMANDS } from "@nyaaai/cli/commands";
import { BUDGET_CEILINGS, BUDGET_NAMES, BUDGETS } from "@nyaaai/contract/fetch";
import { ISSUE_MESSAGES } from "@nyaaai/contract/issues";
import { stringifyJson } from "@nyaaai/contract/json";
import { CONTRACT_VERSION } from "@nyaaai/contract/shape";
import * as strict from "@nyaaai/contract/strictSchema";
import * as httpDates from "@nyaaai/contract/time";
import "@nyaaai/contract/shapes/conversation";
import "@nyaaai/contract/shapes/files";
import "@nyaaai/contract/shapes/handoff";
import "@nyaaai/contract/shapes/health";
import "@nyaaai/contract/shapes/history";
import "@nyaaai/contract/shapes/lifecycle";
import "@nyaaai/contract/shapes/model";
import "@nyaaai/contract/shapes/provider";
import "@nyaaai/contract/shapes/reminder";
import "@nyaaai/contract/shapes/sessionCut";
import "@nyaaai/contract/shapes/sessions";
import "@nyaaai/contract/shapes/settings";
import "@nyaaai/contract/shapes/shell";
import "@nyaaai/contract/shapes/sources";
import "@nyaaai/contract/shapes/step";
import "@nyaaai/contract/shapes/thread";
import "@nyaaai/contract/shapes/threadEvent";
import "@nyaaai/contract/shapes/tool";
import "@nyaaai/contract/shapes/usage";
import { NYAAAI_SETS, project } from "@nyaaai/testkit/project";
import { pascal, quote, snake } from "@nyaaai/testkit/rustNames";
import "@nyaaai/testkit/tortureShapes";
import "@nyaaai/testkit/trace";
import { base64 } from "./scripts/caseGroups/base64";
import { browse } from "./scripts/caseGroups/browse";
import { budget } from "./scripts/caseGroups/budget";
import { catalog } from "./scripts/caseGroups/catalog";
import { claude } from "./scripts/caseGroups/claude";
import { codec } from "./scripts/caseGroups/codec";
import { contract } from "./scripts/caseGroups/contract";
import { conversation } from "./scripts/caseGroups/conversation";
import { cost } from "./scripts/caseGroups/cost";
import { curated } from "./scripts/caseGroups/curated";
import { disposition } from "./scripts/caseGroups/disposition";
import { effort } from "./scripts/caseGroups/effort";
import { engine } from "./scripts/caseGroups/engine";
import { entry } from "./scripts/caseGroups/entry";
import { env } from "./scripts/caseGroups/env";
import { failure } from "./scripts/caseGroups/failure";
import { files } from "./scripts/caseGroups/files";
import { gate } from "./scripts/caseGroups/gate";
import { handoff } from "./scripts/caseGroups/handoff";
import { headers } from "./scripts/caseGroups/headers";
import { health } from "./scripts/caseGroups/health";
import { jobs } from "./scripts/caseGroups/jobs";
import { journal } from "./scripts/caseGroups/journal";
import { js } from "./scripts/caseGroups/js";
import { json } from "./scripts/caseGroups/json";
import { keyReader } from "./scripts/caseGroups/keyReader";
import { kindGroup } from "./scripts/caseGroups/kind";
import { lifecycle } from "./scripts/caseGroups/lifecycle";
import { local } from "./scripts/caseGroups/local";
import { meter } from "./scripts/caseGroups/meter";
import { native } from "./scripts/caseGroups/native";
import { noticeText } from "./scripts/caseGroups/noticeText";
import { number } from "./scripts/caseGroups/number";
import { order } from "./scripts/caseGroups/order";
import { paths } from "./scripts/caseGroups/paths";
import { pattern } from "./scripts/caseGroups/pattern";
import { pool } from "./scripts/caseGroups/pool";
import { registry } from "./scripts/caseGroups/registry";
import { reminder } from "./scripts/caseGroups/reminder";
import { resolver } from "./scripts/caseGroups/resolver";
import { retention } from "./scripts/caseGroups/retention";
import { retry } from "./scripts/caseGroups/retry";
import { rotation } from "./scripts/caseGroups/rotation";
import { rowKeyGroup } from "./scripts/caseGroups/rowKey";
import { schemaProjection } from "./scripts/caseGroups/schemaProjection";
import { secret } from "./scripts/caseGroups/secret";
import { sessionCut } from "./scripts/caseGroups/sessionCut";
import { sessionFile } from "./scripts/caseGroups/sessionFile";
import { sessions } from "./scripts/caseGroups/sessions";
import { shape } from "./scripts/caseGroups/shape";
import { shell } from "./scripts/caseGroups/shell";
import { sources } from "./scripts/caseGroups/sources";
import { spawn } from "./scripts/caseGroups/spawn";
import { spool } from "./scripts/caseGroups/spool";
import { sse } from "./scripts/caseGroups/sse";
import { stats } from "./scripts/caseGroups/stats";
import { step } from "./scripts/caseGroups/step";
import { strictSchema } from "./scripts/caseGroups/strictSchema";
import { tester } from "./scripts/caseGroups/tester";
import { testkit } from "./scripts/caseGroups/testkit";
import { text } from "./scripts/caseGroups/text";
import { thread } from "./scripts/caseGroups/thread";
import { time } from "./scripts/caseGroups/time";
import { toolHost } from "./scripts/caseGroups/toolHost";
import { transport } from "./scripts/caseGroups/transport";
import { url } from "./scripts/caseGroups/url";
import { usage } from "./scripts/caseGroups/usage";
import { view } from "./scripts/caseGroups/view";
import { windows } from "./scripts/caseGroups/windows";
import { adapterCases } from "./scripts/caseSources/adapter";
import { curatedTableRust } from "./scripts/curatedTable";
import { packListingsRust } from "./scripts/packListings";
import { kindRulesRust, rustModule, rustNamedWholes, rustText, rustTexts, rustWhole } from "./scripts/rustConstants";
import { converse, crash, crashBlocking, misfit, spin, spinBlocking } from "./scripts/testCommands";

////////////////////////////////
//  Functions & Helpers

/** Rust validator issue table. */
function issuesRust(): string {
	const entries = Object.entries(ISSUE_MESSAGES);
	const arms = (text: (code: string, template: string) => string) =>
		entries.map(([code, template]) => `Self::${pascal(code)} => ${text(code, template)},`).join("\n");
	return `//! Generated from the issue table by scripts/contract.ts. Do not edit.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueCode {
${entries.map(([code]) => `${pascal(code)},`).join("\n")}
}

impl IssueCode {
pub fn as_str(&self) -> &'static str {
match self {
${arms((code) => quote(code))}
}
}

pub fn template(&self) -> &'static str {
match self {
${arms((_code, template) => quote(template))}
}
}
}
`;
}

const versionRust = (): string =>
	`//! Generated by scripts/contract.ts. Do not edit.\n\npub const CONTRACT_VERSION: &str = ${JSON.stringify(CONTRACT_VERSION)};\n`;

/** The strict schema keyword policy. */
const strictPolicyRust = (): string =>
	rustModule("The strict JSON Schema keyword policy.", [
		rustTexts("TYPES", strict.TYPES),
		rustTexts("VALIDATED", strict.VALIDATED),
		rustTexts("ANNOTATIONS", strict.ANNOTATIONS),
		rustTexts("DROPPED", strict.DROPPED),
		rustTexts("MAPS", strict.MAPS),
		rustTexts("SINGLES", strict.SINGLES),
		rustTexts("LISTS", strict.LISTS),
		rustWhole("MAX_SCHEMA_DEPTH", "usize", strict.MAX_SCHEMA_DEPTH),
		rustWhole("MAX_VALIDATE_DEPTH", "usize", strict.MAX_VALIDATE_DEPTH),
		rustWhole("MAX_STEPS", "usize", strict.MAX_STEPS),
		rustWhole("MAX_ISSUES", "usize", strict.MAX_ISSUES),
	]);

/** The HTTP date tokens. */
const timeTokensRust = (): string =>
	rustModule("The HTTP date tokens.", [
		rustTexts("MONTHS", httpDates.MONTHS),
		rustTexts("SHORT_DAYS", httpDates.SHORT_DAYS),
		rustTexts("LONG_DAYS", httpDates.LONG_DAYS),
	]);

/** The budget presets, their ceilings and the longest server wait. */
const budgetsRust = (): string =>
	rustModule("The budget presets, their ceilings and the longest server wait.", [
		rustWhole("MAX_TOTAL_MS", "u64", BUDGET_CEILINGS.totalMs),
		rustWhole("MAX_IDLE_MS", "u64", BUDGET_CEILINGS.idleMs),
		rustWhole("MAX_BYTES", "u64", BUDGET_CEILINGS.maxBytes),
		rustWhole("MAX_SERVER_WAIT_MS", "u64", httpDates.MAX_SERVER_WAIT_MS),
		rustNamedWholes(
			"PRESETS",
			BUDGET_NAMES.map((name) => [name, [BUDGETS[name].totalMs, BUDGETS[name].idleMs, BUDGETS[name].maxBytes]]),
			"Each preset's total, idle and bytes, in table order.",
		),
	]);

/** The adapter's limits and texts. */
const adapterTextsRust = (): string => {
	const faults = adapter.FAULT_TEXTS;
	return rustModule("The adapter's limits and texts.", [
		rustWhole("MAX_FRAME_BYTES", "usize", adapter.MAX_FRAME_BYTES, "Oversized lines stay unread."),
		rustWhole("EXIT_REJECTED", "u8", adapter.EXIT_REJECTED),
		rustText("CRASHED", adapter.CRASHED),
		rustText("MISFIT", adapter.MISFIT),
		rustText("BAD_INPUT", adapter.BAD_INPUT),
		rustText("INTERRUPTED", adapter.INTERRUPTED),
		rustText("NO_COMMAND", adapter.NO_COMMAND),
		rustText("OVERSIZED_FRAME", faults.oversizedFrame),
		rustText("NOT_JSON", faults.notJson),
		rustText("NOT_HOST_FRAME", faults.notHostFrame),
		rustText("SAY_HELLO", faults.sayHello),
		rustText("GREETED_TWICE", faults.greetedTwice),
		rustText("RUN_OPEN", faults.runOpen),
		rustText("NO_SUCH_RUN", faults.noSuchRun),
		rustText("NO_SUCH_REQUEST", faults.noSuchRequest),
		rustText("REJECT_REASON", adapter.REJECT_REASON),
	]);
};

/** The model tester's tool listings and Schema check schema. */
const testerListingsRust = (): string =>
	rustModule("The model tester's tool listings and answer schema.", [
		...Object.values(TESTER_DESCRIPTORS).map((descriptor) => {
			const texts = [
				rustText("DESCRIPTION", descriptor.description),
				rustText("INPUT", stringifyJson(descriptor.inputSchema)),
				rustText("OUTPUT", stringifyJson(descriptor.outputSchema)),
			];
			return `pub mod ${snake(descriptor.name)} {\n${texts.join("")}}\n`;
		}),
		rustText("OCEAN_SCHEMA", stringifyJson(OCEAN_SCHEMA), "What the Schema check sends."),
	]);

////////////////////////////////
//  Project

export default project({
	sets: {
		frames: NYAAAI_SETS.frames,
		tree: NYAAAI_SETS.tree,
		sessionCut: {
			crate: "nyaaai_contract",
			module: "shapes::session_cut",
			file: "rust/contract/src/shapes/session_cut.rs",
		},
		conversation: {
			crate: "nyaaai_contract",
			module: "shapes::conversation",
			file: "rust/contract/src/shapes/conversation.rs",
		},
		handoff: { crate: "nyaaai_contract", module: "shapes::handoff", file: "rust/contract/src/shapes/handoff.rs" },
		thread: { crate: "nyaaai_contract", module: "shapes::thread", file: "rust/contract/src/shapes/thread.rs" },
		history: { crate: "nyaaai_contract", module: "shapes::history", file: "rust/contract/src/shapes/history.rs" },
		threadEvent: {
			crate: "nyaaai_contract",
			module: "shapes::thread_event",
			file: "rust/contract/src/shapes/thread_event.rs",
		},
		sessions: {
			crate: "nyaaai_contract",
			module: "shapes::sessions",
			file: "rust/contract/src/shapes/sessions.rs",
		},
		provider: {
			crate: "nyaaai_contract",
			module: "shapes::provider",
			file: "rust/contract/src/shapes/provider.rs",
		},
		model: { crate: "nyaaai_contract", module: "shapes::model", file: "rust/contract/src/shapes/model.rs" },
		step: { crate: "nyaaai_contract", module: "shapes::step", file: "rust/contract/src/shapes/step.rs" },
		usage: { crate: "nyaaai_contract", module: "shapes::usage", file: "rust/contract/src/shapes/usage.rs" },
		settings: {
			crate: "nyaaai_contract",
			module: "shapes::settings",
			file: "rust/contract/src/shapes/settings.rs",
		},
		health: { crate: "nyaaai_contract", module: "shapes::health", file: "rust/contract/src/shapes/health.rs" },
		reminder: {
			crate: "nyaaai_contract",
			module: "shapes::reminder",
			file: "rust/contract/src/shapes/reminder.rs",
		},
		files: { crate: "nyaaai_contract", module: "shapes::files", file: "rust/contract/src/shapes/files.rs" },
		shell: { crate: "nyaaai_contract", module: "shapes::shell", file: "rust/contract/src/shapes/shell.rs" },
		sources: { crate: "nyaaai_contract", module: "shapes::sources", file: "rust/contract/src/shapes/sources.rs" },
		lifecycle: {
			crate: "nyaaai_contract",
			module: "shapes::lifecycle",
			file: "rust/contract/src/shapes/lifecycle.rs",
		},
		tool: { crate: "nyaaai_contract", module: "shapes::tool", file: "rust/contract/src/shapes/tool.rs" },
		torture: { crate: "nyaaai_testkit", module: "torture_shapes", file: "rust/testkit/src/torture_shapes.rs" },
		trace: { crate: "nyaaai_testkit", module: "trace_shapes", file: "rust/testkit/src/trace_shapes.rs" },
	},
	external: {},
	schemaOnly: ["caseFile"],
	groups: [
		json,
		js,
		order,
		base64,
		headers,
		shape,
		contract,
		time,
		number,
		text,
		url,
		pattern,
		strictSchema,
		sessionCut,
		sessionFile,
		handoff,
		thread,
		sessions,
		paths,
		files,
		shell,
		sources,
		env,
		windows,
		spool,
		spawn,
		jobs,
		journal,
		claude,
		testkit,
		noticeText,
		reminder,
		effort,
		sse,
		step,
		failure,
		native,
		schemaProjection,
		codec,
		transport,
		budget,
		secret,
		entry,
		rowKeyGroup,
		curated,
		registry,
		view,
		retention,
		disposition,
		catalog,
		browse,
		kindGroup,
		local,
		resolver,
		retry,
		pool,
		cost,
		usage,
		gate,
		keyReader,
		health,
		lifecycle,
		meter,
		stats,
		engine,
		conversation,
		toolHost,
		rotation,
		tester,
	],
	runs: adapterCases,
	cases: { crate: "nyaaai_cli", module: "cases", dir: "rust/cli/src/cases" },
	commands: new Map([
		...COMMANDS,
		["testkit.converse", converse],
		["testkit.crash", crash],
		["testkit.crashBlocking", crashBlocking],
		["testkit.spin", spin],
		["testkit.spinBlocking", spinBlocking],
		["testkit.misfit", misfit],
	]),
	rustAdapter: {
		build: [
			"cargo",
			"build",
			"--quiet",
			"--locked",
			"--manifest-path",
			"rust/Cargo.toml",
			"-p",
			"nyaaai-cli",
			"--features",
			"cases",
		],
		run: ["rust/target/debug/nyaaai", "serve"],
	},
	tests: ["bun", "test"],
	prompts: "prompts",
	roundTrip: "contract.roundTrip",
	generated: [
		() =>
			new Map([
				["rust/contract/src/issues.rs", issuesRust()],
				["rust/contract/src/version.rs", versionRust()],
				["rust/contract/src/strict_policy.rs", strictPolicyRust()],
				["rust/contract/src/time_tokens.rs", timeTokensRust()],
				["rust/contract/src/adapter_texts.rs", adapterTextsRust()],
				["rust/contract/src/budgets.rs", budgetsRust()],
				["rust/agentic/src/models/curated_table.rs", curatedTableRust()],
				["rust/agentic/src/thread/kind_rules.rs", kindRulesRust()],
				["rust/agentic/src/model_test/listings.rs", testerListingsRust()],
			]),
		packListingsRust,
	],
});
