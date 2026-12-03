// One entry's key status; a newer read drops the last.

import { type Span, span } from "@nyaaai/contract/fetch";
import type { KeyState } from "@nyaaai/contract/shapes/provider";
import type { Budget } from "@nyaaai/contract/shapes/step";
import type { Scheduler } from "@nyaaai/contract/time";

////////////////////////////////
//  Classes

export class KeyReader {
	private abort: AbortController | undefined;
	private limit: Span | undefined;
	private readonly running = new Set<Promise<void>>();

	constructor(
		/** Each check's clock. */
		private readonly scheduler: Scheduler,
		/** Each check's span opens from it. */
		private readonly budget: Budget,
		/** Undefined: the check ended without effect. */
		private readonly check: (span: Span) => Promise<KeyState | undefined>,
		private readonly shown: (state: KeyState) => void,
	) {}

	/** Shows `checking`, then the state; a failed or late check shows `unreachable`. */
	read(): Promise<void> {
		this.dispose();
		const abort = new AbortController();
		this.abort = abort;
		this.shown({ kind: "checking" });
		const limit = span(this.scheduler, this.budget, abort.signal);
		if (this.abort === abort) this.limit = limit;
		const raced = new Promise<KeyState | undefined>((resolve, reject) => {
			const end = () => reject(limit.signal.reason);
			if (limit.signal.aborted) return end();
			limit.signal.addEventListener("abort", end, { once: true });
			try {
				this.check(limit).then(resolve, reject);
			} catch (error) {
				reject(error);
			}
		});
		const ended = raced.then(
			(state) => {
				if (state !== undefined && !abort.signal.aborted) this.shown(state);
			},
			() => {
				if (!abort.signal.aborted) this.shown({ kind: "unreachable" });
			},
		);
		const running = ended.finally(() => {
			limit.clear();
			this.running.delete(running);
		});
		this.running.add(running);
		return running;
	}

	/** A check is running, including dropped ones until they end. */
	busy(): boolean {
		return this.running.size > 0;
	}

	/** Answers when no check is running, having waited for those that were. */
	async idle(): Promise<void> {
		while (this.running.size > 0) await Promise.allSettled([...this.running]);
	}

	/** Drops the running check, its timer at once. */
	dispose(): void {
		this.abort?.abort();
		this.limit?.clear();
	}
}
