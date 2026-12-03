// What settings sections are built from.

import type { StateText } from "@nyaaai/agentic/settings/providerRows";
import { type KeyboardEvent, type ReactNode, type Ref, useId } from "react";

////////////////////////////////
//  Interfaces & Types

export interface SegmentOption<T extends string> {
	value: T;
	label: ReactNode;
}

////////////////////////////////
//  Constants

/** Joins facts on one line. */
export const DOT = ` ${String.fromCharCode(0xb7)} `;

////////////////////////////////
//  Functions & Helpers

/** Enter and Space activate. */
export function onActivate(action: () => void): (event: KeyboardEvent) => void {
	return (event) => {
		if (event.key !== "Enter" && event.key !== " ") return;
		event.preventDefault();
		event.stopPropagation();
		action();
	};
}

////////////////////////////////
//  Components

/** The page's heading; links sit right. */
export function Title({ text, children }: { text: string; children?: ReactNode }) {
	return (
		<div className="title">
			<h1>{text}</h1>
			{children}
		</div>
	);
}

export function Section(props: {
	title: string;
	/** Dim text beside the title. */
	note?: string;
	/** At the heading's right. */
	links?: ReactNode;
	children: ReactNode;
}) {
	return (
		<section>
			<h2>
				{props.title}
				{props.note === undefined ? null : <span className="note">{props.note}</span>}
				{props.links === undefined ? null : <span className="links">{props.links}</span>}
			</h2>
			{props.children}
		</section>
	);
}

export function Row(props: {
	label?: string;
	/** The labelled control's id. */
	htmlFor?: string;
	/** Stacks its contents, label at the top. */
	stacked?: boolean;
	children: ReactNode;
}) {
	const stacked = props.stacked === true;
	return (
		<div className={stacked ? "row top" : "row"}>
			{props.htmlFor === undefined ? (
				<div className="label">{props.label}</div>
			) : (
				<label className="label" htmlFor={props.htmlFor}>
					{props.label}
				</label>
			)}
			<div className={stacked ? "stack" : "controls"}>{props.children}</div>
		</div>
	);
}

export function LinkButton(props: { onClick: () => void; ref?: Ref<HTMLButtonElement>; children: ReactNode }) {
	return (
		<button type="button" className="link" ref={props.ref} onClick={props.onClick}>
			{props.children}
		</button>
	);
}

/** Without `onClick` it submits its form. */
export function ActionButton(props: {
	onClick?: () => void;
	disabled?: boolean;
	/** The click may cost money. */
	spends?: boolean;
	children: ReactNode;
}) {
	return (
		<button
			type={props.onClick === undefined ? "submit" : "button"}
			className={props.spends === true ? "action spend" : "action"}
			disabled={props.disabled}
			onClick={props.onClick}
		>
			{props.children}
		</button>
	);
}

export function Checkbox(props: {
	label: string;
	checked: boolean;
	disabled?: boolean;
	onChange: (checked: boolean) => void;
}) {
	return (
		<label className="checkbox">
			<input
				type="checkbox"
				checked={props.checked}
				disabled={props.disabled}
				onChange={(event) => props.onChange(event.target.checked)}
			/>
			{props.label}
		</label>
	);
}

/** One of a few, side by side. */
export function Segments<T extends string>(props: {
	label: string;
	options: readonly SegmentOption<T>[];
	value: T;
	onChange: (value: T) => void;
}) {
	const name = useId();
	return (
		<fieldset className="segments" aria-label={props.label}>
			{props.options.map(({ value, label }) => (
				<label key={value} className={value === props.value ? "on" : ""}>
					<input
						type="radio"
						name={name}
						value={value}
						checked={value === props.value}
						onChange={() => props.onChange(value)}
					/>
					{label}
				</label>
			))}
		</fieldset>
	);
}

export function Mark({ on }: { on: boolean }) {
	return <span className={`codicon codicon-${on ? "check" : "dash"} ${on ? "yes" : "no"}`} />;
}

/** A dot for its tone, then its text. */
export function Status({ state: { tone, text } }: { state: StateText }) {
	if (tone === undefined) return text === undefined ? null : <span className="dim">{text}</span>;
	return (
		<span className="status">
			<span className={`dot ${tone}`} />
			{text}
		</span>
	);
}

/** Why something was not done. */
export function Refusal({ text }: { text: string | null }) {
	if (text === null) return null;
	return (
		<span className="refusal" role="alert">
			<span className="codicon codicon-warning warn" />
			{text}
		</span>
	);
}
