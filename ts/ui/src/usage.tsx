// The usage tables: features, models and their requests.

import {
	durationText,
	failedText,
	failureText,
	featureText,
	speedText,
	spentText,
	tokensText,
} from "@nyaaai/agentic/usage/text";
import type { UsageAsk, UsageModelRow, UsageRequestRow } from "@nyaaai/contract/shapes/usage";
import { Fragment, type ReactNode, useEffect } from "react";
import { Checkbox, DOT, LinkButton, onActivate, Row, Segments } from "./parts";
import { useRead } from "./settings";

////////////////////////////////
//  Interfaces & Types

export interface UsageProps {
	/** The tab the page saved, or none. */
	saved: UsageAsk | null;
	/** What the page saves next. */
	onChange(ask: UsageAsk): void;
}

////////////////////////////////
//  Constants

const DEFAULT_ASK: UsageAsk = { feature: "chat", model: null, entry: null, failures: false };

const HEADERS: ReadonlyArray<{ label: string; num?: boolean }> = [
	{ label: "Model" },
	{ label: "Calls", num: true },
	{ label: "Cost", num: true },
	{ label: "In", num: true },
	{ label: "Out", num: true },
	{ label: "First token", num: true },
	{ label: "Speed", num: true },
	{ label: "Failed" },
];

////////////////////////////////
//  Functions & Helpers

function opens(row: UsageModelRow, open: Pick<UsageAsk, "model" | "entry">): boolean {
	return open.model === row.model && open.entry === row.entry;
}

/** A date stays a number in the contract. */
function when(at: number): string {
	const date = new Date(at);
	const time = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
	return date.toDateString() === new Date().toDateString()
		? time
		: `${date.toLocaleDateString([], { month: "short", day: "numeric" })} ${time}`;
}

////////////////////////////////
//  Components

function ModelLine({ row, open, onToggle }: { row: UsageModelRow; open: boolean; onToggle: () => void }) {
	return (
		<tr
			className={`model${open ? " open" : ""}`}
			tabIndex={0}
			aria-expanded={open}
			onClick={onToggle}
			onKeyDown={onActivate(onToggle)}
		>
			<td title={row.display}>
				<span className={`codicon codicon-chevron-${open ? "down" : "right"} twisty`} />
				{row.label}
				{row.via === null ? null : <span className="dim">{`${DOT}${row.via}`}</span>}
			</td>
			<td className="num">{row.calls.toLocaleString()}</td>
			<td className="num">{spentText(row.usd, row.estimated)}</td>
			<td className="num">{tokensText(row.in)}</td>
			<td className="num">{tokensText(row.out)}</td>
			<td className="num">{durationText(row.firstTokenMs)}</td>
			<td className="num">{speedText(row.tokensPerSecond)}</td>
			<td className={row.rate >= 0.1 ? "bad" : ""}>{failedText(row)}</td>
		</tr>
	);
}

function RequestLine({ request }: { request: UsageRequestRow }) {
	return (
		<tr className="request">
			<td>
				{when(request.at)}
				{request.lane === null ? null : ` ${request.lane}`}
			</td>
			<td>{request.provider ?? "-"}</td>
			<td className={request.failed ? "bad" : ""}>
				{request.failed ? failureText(request.finish) : request.finish}
			</td>
			<td className="num">{request.in?.toLocaleString() ?? "-"}</td>
			<td className="num">{request.out?.toLocaleString() ?? "-"}</td>
			<td className="num">{durationText(request.firstTokenMs)}</td>
			<td className="num" title="Routing">
				{durationText(request.routingMs)}
			</td>
			<td className="app" title={request.app ?? undefined}>
				<bdi>{request.app ?? ""}</bdi>
			</td>
		</tr>
	);
}

export function Usage({ saved, onChange }: UsageProps) {
	const ask = saved ?? DEFAULT_ASK;
	const { feature, failures } = ask;
	const { outcome, retry } = useRead({ type: "usage", ask }, true);
	const view = outcome?.kind === "done" ? outcome.value.usage : null;

	useEffect(() => {
		if (view === null) return;
		const shown = view.features.find((each) => each.feature === feature);
		const busiest = view.features.find((each) => each.calls > 0);
		if (shown === undefined) {
			onChange({ feature: busiest?.feature ?? "chat", model: null, entry: null, failures: false });
		} else if (saved === null && busiest !== undefined && shown.calls === 0) {
			onChange({ feature: busiest.feature, model: null, entry: null, failures: false });
		}
	}, [view, feature, saved, onChange]);

	const pick = (next: string) => onChange({ feature: next, model: null, entry: null, failures: false });
	const toggle = (row: UsageModelRow) => {
		onChange(
			opens(row, ask)
				? { feature, model: null, entry: null, failures: false }
				: { feature, model: row.model, entry: row.entry, failures: false },
		);
	};

	let body: ReactNode;
	if (outcome === undefined) body = <span className="dim">Loading</span>;
	else if (view === null)
		body = (
			<span className="dim">
				Usage records could not be read. <LinkButton onClick={retry}>Retry</LinkButton>
			</span>
		);
	else if (view.rows.length === 0) body = <span className="dim">No requests yet.</span>;
	else
		body = (
			<div className="scroll usage">
				<table>
					<thead>
						<tr>
							{HEADERS.map(({ label, num }) => (
								<th key={label} className={num === true ? "num" : ""}>
									{label}
								</th>
							))}
						</tr>
					</thead>
					<tbody>
						{view.rows.map((row) => {
							const open = view.open !== null && opens(row, view.open) ? view.open : null;
							return (
								<Fragment key={`${row.model}\n${row.entry ?? ""}`}>
									<ModelLine row={row} open={open !== null} onToggle={() => toggle(row)} />
									{open === null ? null : (
										<>
											<tr className="request filter">
												<td colSpan={HEADERS.length}>
													<Checkbox
														label="Failures only"
														checked={failures}
														onChange={(next) => onChange({ ...ask, failures: next })}
													/>
												</td>
											</tr>
											{open.requests.map((request) => (
												<RequestLine key={request.id} request={request} />
											))}
											{open.more === 0 ? null : (
												<tr className="request">
													<td colSpan={HEADERS.length} className="dim">
														{open.more.toLocaleString()} older
													</td>
												</tr>
											)}
										</>
									)}
								</Fragment>
							);
						})}
					</tbody>
				</table>
			</div>
		);

	return (
		<Row label="Usage" stacked>
			{view === null ? null : (
				<Segments
					label="Usage feature"
					value={feature}
					onChange={pick}
					options={view.features.map((each) => ({
						value: each.feature,
						label: (
							<>
								{featureText(each.feature)}
								<span className="calls">{each.calls.toLocaleString()}</span>
							</>
						),
					}))}
				/>
			)}
			{body}
			<span className="dim note">Last 90 days, this machine.</span>
		</Row>
	);
}
