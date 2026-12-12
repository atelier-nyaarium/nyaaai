// Run messages and openness.

////////////////////////////////
//  Interfaces & Types

/** Next action after step. */
export type Next =
	/** Cap reached; waits trail. */
	| { kind: "capped" }
	/** Next step after messages. */
	| { kind: "goes"; taken: readonly string[] }
	/** Nothing more; sealed. */
	| { kind: "ended" };

////////////////////////////////
//  Classes

export class RunInbox {
	/** Untaken messages, oldest first. */
	private waiting: string[] = [];
	private sealed = false;

	/** Join availability. */
	open(): boolean {
		return !this.sealed;
	}

	/** False once sealed. */
	join(id: string): boolean {
		if (this.sealed) return false;
		this.waiting.push(id);
		return true;
	}

	/** False after taking. */
	withdraw(id: string): boolean {
		const at = this.waiting.indexOf(id);
		if (at < 0) return false;
		this.waiting.splice(at, 1);
		return true;
	}

	/** Resolves cap, take, closure. */
	next(more: boolean, atCap: boolean): Next {
		const waits = this.waiting.length > 0;
		if ((more || waits) && atCap) {
			this.sealed = true;
			return { kind: "capped" };
		}
		if (!more && !waits) {
			this.sealed = true;
			return { kind: "ended" };
		}
		return { kind: "goes", taken: this.waiting.splice(0) };
	}

	/** Leftovers trail the run. */
	seal(): void {
		this.sealed = true;
	}
}
