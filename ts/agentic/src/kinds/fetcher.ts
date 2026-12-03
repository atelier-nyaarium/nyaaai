// One shared, cached read with a wait after a failure.

import { type Span, span } from "@nyaaai/contract/fetch";
import type { Budget } from "@nyaaai/contract/shapes/step";
import type { Scheduler } from "@nyaaai/contract/time";
import { told } from "./join";

////////////////////////////////
//  Interfaces & Types

export interface FetcherDeps<T> {
	scheduler: Scheduler;
	/** Each read's span opens from it. */
	budget: Budget;
	/** Throws when the read fails. */
	read(limit: Span): Promise<T>;
	/** Told once a value is stored. */
	refreshed?: (() => void) | undefined;
	/** How long a value holds; default `TTL_MS`. */
	ttlMs?: number | undefined;
}

////////////////////////////////
//  Constants

/** The twelve hours a good listing holds. */
export const TTL_MS = 12 * 60 * 60 * 1000;

/** The wait after a failed read. */
export const RETRY_MS = 60_000;

////////////////////////////////
//  Classes

/** The last good value and the one read in flight. */
export class Fetcher<T> {
	private held: { value: T; at: number } | undefined;
	private failedAt: number | undefined;
	private inflight: Promise<T | undefined> | undefined;
	/** Key changes so far. */
	private keyed = 0;

	constructor(private readonly d: FetcherDeps<T>) {}

	/** The last good value, whatever its age. */
	get good(): T | undefined {
		return this.held?.value;
	}

	get running(): boolean {
		return this.inflight !== undefined;
	}

	/** Serves a fresh value, or the last one soon after a failure; else one shared read. */
	fetched(): Promise<T | undefined> {
		const now = this.d.scheduler.nowMs();
		const fresh = this.held !== undefined && now - this.held.at < (this.d.ttlMs ?? TTL_MS);
		const waits = this.failedAt !== undefined && now - this.failedAt < RETRY_MS;
		return fresh || waits ? Promise.resolve(this.good) : this.refreshNow();
	}

	/** Forgets a failure, so the next call may read. */
	retry(): void {
		this.failedAt = undefined;
	}

	/** Reads whatever the value's age, or joins the read in flight. */
	refreshNow(): Promise<T | undefined> {
		if (this.inflight !== undefined) return this.inflight;
		// Held first: the read may ask.
		let settle: (refresh: Promise<T | undefined>) => void = () => {};
		const inflight = new Promise<T | undefined>((resolve) => {
			settle = resolve;
		});
		this.inflight = inflight;
		settle(this.refresh());
		return inflight;
	}

	/** The key changed: the read in flight is dropped and made again once it ends. */
	rekeyed(): void {
		this.keyed += 1;
	}

	/** Settles when no read is running. */
	async idle(): Promise<void> {
		while (this.inflight !== undefined) await Promise.allSettled([this.inflight]);
	}

	private async refresh(): Promise<T | undefined> {
		try {
			let began: number;
			do {
				began = this.keyed;
				await this.read(began);
			} while (began !== this.keyed);
			return this.good;
		} finally {
			this.inflight = undefined;
		}
	}

	/** One read; what it came to counts only for the key it began with. */
	private async read(began: number): Promise<void> {
		const limit = span(this.d.scheduler, this.d.budget);
		try {
			const value = await this.d.read(limit);
			if (began !== this.keyed) return;
			this.held = { value, at: this.d.scheduler.nowMs() };
			this.failedAt = undefined;
		} catch {
			if (began === this.keyed) this.failedAt = this.d.scheduler.nowMs();
			return;
		} finally {
			limit.clear();
		}
		told(this.d.refreshed);
	}
}
