// The picked models, the models table and the retention switch.

import { tokensText } from "@nyaaai/agentic/usage/text";
import { fixedText } from "@nyaaai/contract/number";
import type { TableRow } from "@nyaaai/contract/shapes/settings";
import type { Effort } from "@nyaaai/contract/shapes/step";
import { asciiLower } from "@nyaaai/contract/text";
import { Fragment, type ReactNode, useId, useState } from "react";
import { Checkbox, Mark, onActivate, Row } from "./parts";
import { useSettings, useShown } from "./settings";

////////////////////////////////
//  Interfaces & Types

/** A use's name, and its label here. */
export interface LabelledUse {
	use: string;
	label: string;
}

interface Column {
	label: string;
	kind?: "num" | "mark";
	/** Missing values sort last. */
	sort?: (row: TableRow) => number | string | undefined;
}

interface Sort {
	column: Column;
	descending: boolean;
}

////////////////////////////////
//  Constants

const COLUMNS: readonly Column[] = [
	{ label: "Chat", kind: "mark", sort: (row) => (row.shown ? 0 : 1) },
	{ label: "Model", sort: (row) => asciiLower(row.label) },
	{ label: "Via", sort: (row) => (row.via === undefined ? undefined : asciiLower(row.via.label)) },
	{ label: "Context", kind: "num", sort: (row) => row.context },
	{ label: "In $/M", kind: "num", sort: (row) => row.prompt?.[0] },
	{ label: "Out $/M", kind: "num", sort: (row) => row.completion?.[0] },
	{ label: "Tool+", kind: "mark" },
	{ label: "Schema", kind: "mark", sort: (row) => (row.schema ? 0 : 1) },
	{ label: "Reasoning", kind: "mark", sort: (row) => (row.reasoning ? 0 : 1) },
	{ label: "Cache", sort: (row) => row.cache },
];

const ZDR_ONLY = "Only allow ZDR models";

////////////////////////////////
//  Functions & Helpers

function sorted(rows: readonly TableRow[], sort: Sort | null): readonly TableRow[] {
	const key = sort?.column.sort;
	if (key === undefined) return rows;
	const order = sort?.descending === true ? -1 : 1;
	return [...rows].sort((a, b) => {
		const left = key(a);
		const right = key(b);
		if (left === undefined || right === undefined) return Number(left === undefined) - Number(right === undefined);
		return (left < right ? -1 : left > right ? 1 : 0) * order;
	});
}

function priceText({ prompt, completion }: TableRow, side: "prompt" | "completion"): string {
	if (prompt !== undefined && completion !== undefined && [...prompt, ...completion].every((each) => each === 0))
		return "free";
	const range = side === "prompt" ? prompt : completion;
	if (range === undefined) return "";
	const [low, high] = range;
	return low === high ? fixedText(low, 2) : `${fixedText(low, 2)}-${fixedText(high, 2)}`;
}

////////////////////////////////
//  Components

function ModelPick({ use, label }: LabelledUse) {
	const { snapshot, edit } = useSettings();
	const view = snapshot.models?.uses.find((each) => each.use === use);
	const [model, showModel, restoreModel] = useShown(view?.pick.picked ?? "");
	const [effort, showEffort, restoreEffort] = useShown<Effort | "">(view?.pick.effort ?? "");
	if (snapshot.models === null) return <span className="dim">Loading models</span>;
	if (view === undefined || view.options.length === 0) return <span className="dim">No models</span>;

	const picked = view.options.find(({ key }) => key === model);
	const pick = async (next: string) => {
		showModel(next);
		if (!(await edit({ type: "pick", use, model: next }, { list: label }))) restoreModel();
	};
	const pickEffort = async (next: Effort) => {
		showEffort(next);
		if (!(await edit({ type: "effort", use, effort: next }))) restoreEffort();
	};
	let efforts: ReactNode = null;
	if (picked !== undefined && picked.efforts.length > 0)
		efforts = (
			<select
				aria-label={`${label} effort`}
				className="effort"
				value={effort}
				onChange={(event) => void pickEffort(event.target.value as Effort)}
			>
				{effort === "" ? (
					<option value="" disabled>
						default
					</option>
				) : null}
				{picked.efforts.map((each) => (
					<option key={each} value={each}>
						{each}
					</option>
				))}
			</select>
		);
	else if (picked !== undefined && effort !== "") efforts = <span className="dim">{effort}</span>;
	return (
		<>
			<select
				aria-label={`${label} model`}
				className="model"
				value={picked?.key ?? ""}
				onChange={(event) => void pick(event.target.value)}
			>
				{picked === undefined ? <option value="" disabled hidden /> : null}
				{view.options.map((option) => (
					<option key={option.key} value={option.key}>
						{option.label}
					</option>
				))}
			</select>
			{efforts}
			{picked === undefined ? null : <span className="dim facts">{picked.facts}</span>}
			{view.pick.marked ? (
				<span className="codicon codicon-warning warn" title="The configured model is unavailable." />
			) : null}
		</>
	);
}

/** A row for each use, in this order. */
export function ModelPicks({ uses }: { uses: readonly LabelledUse[] }) {
	return uses.map(({ use, label }) => (
		<Row key={use} label={label}>
			<ModelPick use={use} label={label} />
		</Row>
	));
}

function ModelLine({ row }: { row: TableRow }) {
	const { edit } = useSettings();
	const [shown, show, restore] = useShown(row.shown);
	const { key: model, addedBy } = row;
	const change = async (next: boolean) => {
		show(next);
		if (!(await edit({ type: "showModel", model, shown: next }))) restore();
	};
	return (
		<tr className={shown && row.status === "ok" ? "" : "muted"}>
			<td className="mark">
				<input
					type="checkbox"
					aria-label={`Show ${row.label} in chat`}
					checked={shown}
					onChange={(event) => void change(event.target.checked)}
				/>
			</td>
			<td title={row.display}>
				{row.label}
				{row.warning === undefined ? null : (
					<span className="codicon codicon-warning warn flag" title={row.warning} />
				)}
			</td>
			<td className="dim">{row.via?.label}</td>
			<td className="num">{row.context === undefined ? "" : tokensText(row.context)}</td>
			<td className="num">{priceText(row, "prompt")}</td>
			<td className="num">{priceText(row, "completion")}</td>
			<td className="mark">
				<Mark on={row.tools} />
			</td>
			<td className="mark">
				<Mark on={row.schema} />
			</td>
			<td className="mark">
				<Mark on={row.reasoning} />
			</td>
			<td>{row.cache}</td>
			<td className="mark">
				{addedBy === undefined ? null : (
					<button
						type="button"
						className="icon"
						title="Remove"
						aria-label={`Remove ${row.label}`}
						onClick={() => void edit({ type: "removeModel", entry: addedBy, model })}
					>
						<span className="codicon codicon-trash" />
					</button>
				)}
			</td>
		</tr>
	);
}

/** Nothing until there are models. */
export function ModelsTable() {
	const table = useSettings().snapshot.models?.table ?? [];
	const [sort, setSort] = useState<Sort | null>(null);
	if (table.length === 0) return null;
	const pick = (column: Column) =>
		setSort((current) => ({ column, descending: current?.column === column && !current.descending }));
	return (
		<Row label="Models" stacked>
			<div className="scroll models">
				<table>
					<thead>
						<tr>
							{COLUMNS.map((column) => {
								const { label, kind } = column;
								if (column.sort === undefined)
									return (
										<th key={label} className={kind}>
											{label}
										</th>
									);
								const arrow =
									sort?.column !== column ? "unfold" : sort.descending ? "arrow-down" : "arrow-up";
								return (
									<th
										key={label}
										className={`${kind ?? ""} sortable`}
										tabIndex={0}
										onClick={() => pick(column)}
										onKeyDown={onActivate(() => pick(column))}
									>
										{label}
										<span className={`codicon codicon-${arrow} sort`} />
									</th>
								);
							})}
							<th />
						</tr>
					</thead>
					<tbody>
						{table.map((group) => (
							<Fragment key={group.entry ?? ""}>
								<tr className="group">
									<td colSpan={COLUMNS.length + 1}>
										<span className="caption">{group.label}</span>
									</td>
								</tr>
								{sorted(group.rows, sort).map((row) => (
									<ModelLine key={row.key} row={row} />
								))}
							</Fragment>
						))}
					</tbody>
				</table>
			</div>
		</Row>
	);
}

/** `labelled` puts the text in the row's label. */
export function ZdrOnly({ labelled }: { labelled?: boolean }) {
	const { snapshot, edit } = useSettings();
	const id = useId();
	const [on, show, restore] = useShown(snapshot.zdrOnly);
	const change = async (next: boolean) => {
		show(next);
		if (!(await edit({ type: "zdrOnly", on: next }))) restore();
	};
	if (labelled !== true)
		return (
			<Row>
				<Checkbox label={ZDR_ONLY} checked={on} onChange={change} />
			</Row>
		);
	return (
		<Row label={ZDR_ONLY} htmlFor={id}>
			<input id={id} type="checkbox" checked={on} onChange={(event) => void change(event.target.checked)} />
		</Row>
	);
}
