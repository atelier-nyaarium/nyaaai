// A run's joined messages, and whether it takes more.

////////////////////////////////
//  Interfaces & Types

/** What a run does after a step. */
export type Next =
	/** The cap ends the run; what waits trails it. */
	| { kind: "capped" }
	/** Another step, after these messages. */
	| { kind: "goes"; taken: readonly string[] }
	/** Nothing more; sealed. */
	| { kind: "ended" };

////////////////////////////////
//  Classes

export class RunInbox {
	/** Joined messages no step has taken, oldest first. */
	private waiting: string[] = [];
	private sealed = false;

	/** Takes more messages. */
	open(): boolean {
		return !this.sealed;
	}

	/** False once sealed. */
	join(id: string): boolean {
		if (this.sealed) return false;
		this.waiting.push(id);
		return true;
	}

	/** False once a step took it. */
	withdraw(id: string): boolean {
		const at = this.waiting.indexOf(id);
		if (at < 0) return false;
		this.waiting.splice(at, 1);
		return true;
	}

	/** Decides the cap, the take and the close at once. */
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
