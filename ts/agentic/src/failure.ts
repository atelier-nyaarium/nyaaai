// Decoded provider failures.

import type { Failure } from "@nyaaai/contract/shapes/step";
import { asciiLower, trimText } from "@nyaaai/contract/text";

////////////////////////////////
//  Constants

/** How hosts refuse a request larger than the window, lowercase. */
const OVERFLOWS = [
	"maximum context length",
	"context_length_exceeded",
	"prompt is too long",
	"exceeds the available context size",
	"exceeds the maximum number of tokens",
] as const;

////////////////////////////////
//  Interfaces & Types

/** Decoded API error. */
export interface WireError {
	code?: number | string;
	type?: string;
	message?: string;
	metadata?: Record<string, unknown>;
	/** Limit reset time. */
	resetsAt?: string | number;
}

////////////////////////////////
//  Classes

/** A provider request's decoded failure. */
export class ProviderError extends Error {
	constructor(readonly failure: Failure) {
		super(failure.message);
		this.name = "ProviderError";
	}
}

////////////////////////////////
//  Functions & Helpers

/** Status is the category, for failures with no HTTP status. */
export function failed(
	category: Failure["category"],
	message: string,
	extra: Omit<Partial<Failure>, "category" | "message" | "status"> & { status?: Failure["status"] | undefined } = {},
): ProviderError {
	const { status, ...rest } = extra;
	return new ProviderError({ ...rest, category, status: status ?? category, message });
}

/** Undefined for errors no codec decoded. */
export function failureOf(error: unknown): Failure | undefined {
	return error instanceof ProviderError ? error.failure : undefined;
}

/** The error says the request is larger than the window. */
export function overflowed(error: WireError): boolean {
	const said = asciiLower(
		[error.message, error.code, error.type].filter((each) => typeof each === "string").join(" "),
	);
	return OVERFLOWS.some((phrase) => said.includes(phrase));
}

/** Blank counts as missing. */
export function messageOf(value: unknown): string | undefined {
	return typeof value === "string" && trimText(value).length > 0 ? value : undefined;
}
