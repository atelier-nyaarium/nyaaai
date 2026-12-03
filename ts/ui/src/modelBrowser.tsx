// A provider's listed models, and their tests.

import {
	CHECK_TEXTS,
	CHECKS,
	modelAction,
	modelFacts,
	modelHosts,
	modelTag,
	type RecordLine,
	recordLines,
	rowFacts,
	SENT_PARAMETERS,
	searchModels,
} from "@nyaaai/agentic/settings/browser";
import type { StateText } from "@nyaaai/agentic/settings/providerRows";
import { refusalText, statusText } from "@nyaaai/agentic/settings/text";
import { costText, tokensText } from "@nyaaai/agentic/usage/text";
import { fixedText } from "@nyaaai/contract/number";
import type { BrowseModel, ProviderRow } from "@nyaaai/contract/shapes/model";
import type { ProviderView } from "@nyaaai/contract/shapes/provider";
import type { SettingsSnapshot, TestView } from "@nyaaai/contract/shapes/settings";
import { type ReactNode, useEffect, useMemo, useState } from "react";
import type { Answer, Outcome, PageAsk } from "./channel";
import { ActionButton, Checkbox, DOT, LinkButton, Mark, Row } from "./parts";
import { Notice, useSettings } from "./settings";

////////////////////////////////
//  Interfaces & Types

/** What a host keeps of an open browser. */
export interface BrowserState {
	query: string;
	/** Only models that take tools. */
	tools: boolean;
	/** Absent: the first provider. */
	entry?: string;
	/** A row key. */
	selected?: string;
}

/** With no verdict it runs or waits. */
type CheckLine = Pick<RecordLine, "check" | "label" | "note"> & Partial<Pick<RecordLine, "verdict">>;

////////////////////////////////
//  Constants

const TONES = { ok: "yes", warn: "warn", bad: "bad" } as const;

const ICONS = { pass: "check yes", fail: "close bad", "n/a": "dash no" } as const;

////////////////////////////////
//  Functions & Helpers

/** Providers whose kind is known. */
function browsable({ providers, kinds }: SettingsSnapshot): ProviderView[] {
	return providers.filter(({ kind }) => kinds.some((line) => line.kind === kind));
}

function runningTest({ test }: SettingsSnapshot): TestView | null {
	return test === null || test.outcome !== undefined ? null : test;
}

function soFar({ spent, estimated }: TestView): string {
	return `${costText(spent, estimated)} so far`;
}

function dayText(date: string): string {
	return new Date(`${date}T00:00:00`).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

function testLines({ checks }: TestView): CheckLine[] {
	return CHECKS.map((check) => {
		const { verdict, done, passed } = checks[check];
		const label = CHECK_TEXTS[check];
		if (verdict === undefined) return { check, label, note: done === 0 ? "" : `${passed}/${done}` };
		return { check, label, verdict, note: verdict === "n/a" ? verdict : `${passed}/${done}` };
	});
}

function outcomeState(outcome: NonNullable<TestView["outcome"]>, provider: string | undefined): StateText {
	switch (outcome.kind) {
		case "tested":
			if (outcome.verdict.kind === "passed") return { tone: "ok", text: "Added" };
			return { tone: "bad", text: `Not added: ${CHECK_TEXTS[outcome.verdict.gate]} failed` };
		case "cancelled":
			return { text: "Cancelled" };
		case "unavailable":
			return { tone: "bad", text: statusText(outcome) };
		case "refused":
			return { tone: "bad", text: refusalText(outcome.code, provider === undefined ? {} : { provider }) };
		case "error":
			return {};
	}
}

/** Asks again when `ask` changes. Undefined while it loads. */
function useRead<A extends PageAsk>(ask: A) {
	const { client } = useSettings();
	const [tries, setTries] = useState(0);
	const [held, setHeld] = useState<{ key: string; outcome: Outcome<Answer<A["type"]>> } | null>(null);
	const asked = JSON.stringify(ask);
	const key = `${tries} ${asked}`;
	useEffect(() => {
		const abort = new AbortController();
		void client.ask(JSON.parse(asked) as A, abort.signal).then((outcome) => {
			if (!abort.signal.aborted) setHeld({ key, outcome });
		});
		return () => abort.abort();
	}, [client, asked, key]);
	return { outcome: held?.key === key ? held.outcome : undefined, retry: () => setTries((count) => count + 1) };
}

////////////////////////////////
//  Components

function Toned({ state: { tone, text } }: { state: StateText }) {
	return <span className={tone === undefined ? "dim" : TONES[tone]}>{text}</span>;
}

function Card(props: {
	head: string;
	lines: readonly CheckLine[];
	/** The line that runs now. */
	current?: CheckLine["check"] | undefined;
	foot: ReactNode;
	side: ReactNode;
}) {
	return (
		<div className="card">
			<div className="head">{props.head}</div>
			{props.lines.map(({ check, label, verdict, note }) => {
				const runs = verdict === undefined && check === props.current;
				const icon = verdict !== undefined ? ICONS[verdict] : runs ? "circle-filled run" : "circle-outline no";
				return (
					<div key={check} className={verdict === undefined && !runs ? "check dim" : "check"}>
						<span className={`codicon codicon-${icon}`} />
						<span>{label}</span>
						<span className="note">{note}</span>
					</div>
				);
			})}
			<div className="foot">
				{props.foot}
				<span className="side">{props.side}</span>
			</div>
		</div>
	);
}

function TestCard({ test, provider }: { test: TestView; provider: string | undefined }) {
	const { edit } = useSettings();
	const { outcome, free } = test;
	const lines = testLines(test);
	if (outcome === undefined)
		return (
			<Card
				head="Testing"
				lines={lines}
				current={test.current}
				foot={<span>{free === true ? null : soFar(test)}</span>}
				side={<LinkButton onClick={() => void edit({ type: "cancelTest" })}>Cancel</LinkButton>}
			/>
		);
	return (
		<Card
			head={outcome.kind === "tested" ? "Tested" : "Stopped"}
			lines={lines}
			foot={<Toned state={outcomeState(outcome, provider)} />}
			side={
				<>
					{free === true ? null : <span>{costText(test.spent, test.estimated)}</span>}
					<LinkButton onClick={() => void edit({ type: "clearTest" })}>Dismiss</LinkButton>
				</>
			}
		/>
	);
}

/** A model's test, its record, or the offer of one. */
function Action({ entry, model }: { entry: string; model: BrowseModel }) {
	const { snapshot, edit } = useSettings();
	const [asking, setAsking] = useState(false);
	const { test, providers } = snapshot;
	const provider = providers.find(({ id }) => id === entry)?.label;
	const record = snapshot.records[entry]?.[model.id];
	const own = test?.entry === entry && test.model === model.id ? test : null;
	// A record outlives its test.
	if (own !== null && (own.outcome === undefined || record === undefined))
		return <TestCard test={own} provider={provider} />;

	const { state, spent, add, test: offer } = modelAction(model, record, runningTest(snapshot)?.label);
	const ask = async (type: "test" | "addModel") => {
		setAsking(true);
		await edit({ type, entry, model: model.id }, provider === undefined ? {} : { provider });
		setAsking(false);
	};
	const start =
		offer === undefined ? null : (
			<ActionButton spends={!offer.free} disabled={asking || !offer.ready} onClick={() => void ask("test")}>
				{offer.text}
			</ActionButton>
		);
	if (record === undefined || model.curated)
		return (
			<div className="offer">
				{start}
				{state === undefined ? null : <Toned state={state} />}
				{offer?.note === undefined ? null : <Toned state={offer.note} />}
			</div>
		);
	return (
		<Card
			head="Tested"
			lines={recordLines(record)}
			foot={state === undefined ? null : <Toned state={state} />}
			side={
				<>
					<span>{[...(spent === undefined ? [] : [spent]), dayText(record.date)].join(DOT)}</span>
					{add ? (
						<ActionButton disabled={asking} onClick={() => void ask("addModel")}>
							Add
						</ActionButton>
					) : null}
					{start}
				</>
			}
		/>
	);
}

function Hosts({ hosts }: { hosts: readonly ProviderRow[] }) {
	const tokens = (count: number | undefined) => (count === undefined ? "" : tokensText(count));
	const fixed = (value: number | undefined) => (value === undefined ? "" : fixedText(value, 2));
	return (
		<>
			<h3>{`Providers${DOT}${hosts.length}`}</h3>
			<table>
				<thead>
					<tr>
						<th>Provider</th>
						<th className="num">Context</th>
						<th className="num">Max out</th>
						<th>Quant</th>
						<th className="num">In</th>
						<th className="num">Out</th>
						<th className="num">Cache</th>
						<th className="num">Uptime</th>
						<th className="mark">ZDR</th>
					</tr>
				</thead>
				<tbody>
					{modelHosts(hosts).map((host) => (
						<tr key={host.tag || host.name} className={host.zdr ? "" : "muted"}>
							<td>{host.name}</td>
							<td className="num">{tokens(host.context)}</td>
							<td className="num">{tokens(host.maxOutput)}</td>
							<td>{host.quantization}</td>
							<td className="num">{fixed(host.prompt)}</td>
							<td className="num">{fixed(host.completion)}</td>
							<td className="num">{fixed(host.cacheRead)}</td>
							<td className="num">{host.uptime === undefined ? "" : `${fixed(host.uptime)}%`}</td>
							<td className="mark">
								<Mark on={host.zdr} />
							</td>
						</tr>
					))}
				</tbody>
			</table>
		</>
	);
}

function Detail({ entry, model }: { entry: string; model: BrowseModel }) {
	const { outcome, retry } = useRead({ type: "detail", entry, model: model.id });
	const detail = outcome?.kind === "done" ? outcome.value.detail : null;
	let hosts: ReactNode = null;
	if (outcome === undefined) hosts = <div className="dim">Loading details</div>;
	else if (detail === null)
		hosts = (
			<div className="dim">
				Details did not load. <LinkButton onClick={retry}>Retry</LinkButton>
			</div>
		);
	else if (detail.hosts !== undefined) hosts = <Hosts hosts={detail.hosts} />;
	return (
		<div className="detail">
			<h1>{model.label}</h1>
			<div className="id">{model.display}</div>
			{model.description === "" ? null : <div className="description">{model.description}</div>}
			<div className="stats">
				{modelFacts(model, detail).map(({ label, text, date }) => (
					<div key={label}>
						<small>{label}</small>
						{date === undefined ? text : `${text} ${dayText(date)}`}
					</div>
				))}
			</div>
			<div className="parameters">
				{model.parameters.map((parameter) => (
					<span key={parameter} className={SENT_PARAMETERS.includes(parameter) ? "sent" : ""}>
						{parameter}
					</span>
				))}
			</div>
			{hosts}
			<Action entry={entry} model={model} />
		</div>
	);
}

function List(props: {
	entry: string;
	models: readonly BrowseModel[];
	state: BrowserState;
	onChange(state: BrowserState): void;
}) {
	const { entry, models, state, onChange } = props;
	const { query, tools } = state;
	const { snapshot } = useSettings();
	const shown = useMemo(() => searchModels(models, { query, tools }), [models, query, tools]);
	const selected = models.find(({ id }) => id === state.selected);
	const running = runningTest(snapshot);
	return (
		<div className="columns">
			<div>
				<div className="list">
					{shown.map((model) => {
						const { id } = model;
						const testing = running?.entry === entry && running.model === id;
						return (
							<button
								key={id}
								type="button"
								className={id === state.selected ? "item on" : "item"}
								title={model.display}
								onClick={() => onChange({ ...state, selected: id })}
							>
								<span className="tag">{modelTag(model, snapshot.records[entry]?.[id], testing)}</span>
								<span className="model">{model.label}</span>
								<small className="price">{rowFacts(model)}</small>
							</button>
						);
					})}
				</div>
				<div className="count dim">
					{shown.length} of {models.length}
				</div>
			</div>
			{selected === undefined ? (
				<div className="dim">Pick a model.</div>
			) : (
				<Detail key={`${entry}\n${selected.id}`} entry={entry} model={selected} />
			)}
		</div>
	);
}

/** In place of the settings page's own parts. */
export function ModelBrowser(props: { state: BrowserState; onChange(state: BrowserState): void; onBack(): void }) {
	const { state, onChange } = props;
	const providers = browsable(useSettings().snapshot);
	const browsed = providers.find(({ id }) => id === state.entry) ?? providers[0];
	const { outcome, retry } = useRead({ type: "browse", ...(browsed === undefined ? {} : { entry: browsed.id }) });
	let body: ReactNode;
	if (outcome === undefined) body = <div className="dim">Loading models</div>;
	else if (outcome.kind === "done") body = <List {...outcome.value} state={state} onChange={onChange} />;
	else {
		const code = outcome.kind === "refused" ? outcome.code : "unreachable";
		body = (
			<div className="dim">
				{refusalText(code, browsed === undefined ? {} : { provider: browsed.label })}{" "}
				<LinkButton onClick={retry}>Retry</LinkButton>
			</div>
		);
	}
	return (
		<>
			<div className="bar">
				<LinkButton onClick={props.onBack}>
					<span className="codicon codicon-arrow-left" />
					Settings
				</LinkButton>
				{providers.length < 2 ? null : (
					<select
						aria-label="Provider"
						value={browsed?.id}
						onChange={(event) =>
							onChange({ query: state.query, tools: state.tools, entry: event.target.value })
						}
					>
						{providers.map(({ id, label }) => (
							<option key={id} value={id}>
								{label}
							</option>
						))}
					</select>
				)}
				<input
					type="search"
					className="text search"
					placeholder="Search models"
					aria-label="Search models"
					value={state.query}
					onChange={(event) => onChange({ ...state, query: event.target.value })}
				/>
				<Checkbox label="Tools" checked={state.tools} onChange={(tools) => onChange({ ...state, tools })} />
			</div>
			<Notice />
			{body}
		</>
	);
}

/** Opens the browser, at the last test's model. Says what is tested now. */
export function BrowseModels({ onOpen }: { onOpen(state: BrowserState): void }) {
	const { snapshot } = useSettings();
	const { test } = snapshot;
	const running = runningTest(snapshot);
	const last = test === null ? {} : { entry: test.entry, selected: test.model };
	return (
		<Row>
			<ActionButton
				disabled={browsable(snapshot).length === 0}
				onClick={() => onOpen({ query: "", tools: true, ...last })}
			>
				Browse models
			</ActionButton>
			{running === null ? null : (
				<span className="dim">
					{[`Testing ${running.label}`, ...(running.free === true ? [] : [soFar(running)])].join(DOT)}
				</span>
			)}
		</Row>
	);
}
