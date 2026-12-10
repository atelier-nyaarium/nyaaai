// Records of launched trees, so a later host can end them.

import type { Ids } from "@nyaaai/contract/id";
import { numberText } from "@nyaaai/contract/number";
import { type Liveness, type OwnerIdentity, ownerLiveness, type SavedProcess, type StaleFinder } from "./finders";
import type { JobJournal } from "./jobs";

////////////////////////////////
//  Interfaces & Types

/** The consumer's store, shared by every host instance. */
export interface JournalStore {
	/** Throws when unreadable. */
	read(): Promise<SavedProcess[]>;
	/** Before the launch. */
	reserve(record: SavedProcess): Promise<void>;
	/** Replaces the reserved record. */
	bind(record: SavedProcess): Promise<void>;
	retire(records: readonly SavedProcess[]): Promise<void>;
}

export interface JournalPorts {
	store: JournalStore;
	owner: OwnerIdentity;
	ids: Ids;
	/** Null where no finder runs: nothing is verified. */
	finder: StaleFinder | null;
	/** Defaults to `ownerLiveness`. */
	liveness?: (owner: OwnerIdentity) => Promise<Liveness>;
}

////////////////////////////////
//  Classes

/** A record is retired only once its tree is seen gone. */
export class ProcessJournal implements JobJournal {
	private readonly records = new Map<string, SavedProcess>();

	constructor(private readonly ports: JournalPorts) {}

	async reserve(): Promise<string> {
		const { owner, ids, store } = this.ports;
		const marker = `${owner.ownerId}.${numberText(owner.generation)}.${ids.newId()}`;
		const record: SavedProcess = { marker, owner };
		await store.reserve(record);
		this.records.set(marker, record);
		return marker;
	}

	async bind(marker: string, pid: number): Promise<void> {
		const created = (await this.ports.finder?.stamp?.(pid).catch(() => null)) ?? null;
		const record: SavedProcess = {
			...(this.records.get(marker) ?? { marker, owner: this.ports.owner }),
			pid,
			...(created === null ? {} : { created }),
		};
		this.records.set(marker, record);
		await this.ports.store.bind(record);
	}

	/** Kills what is left of the tree first; a record still running stays. */
	async retire(marker: string): Promise<void> {
		const record = this.records.get(marker) ?? { marker, owner: this.ports.owner };
		this.records.delete(marker);
		const { gone } = await this.ended([record]);
		if (gone.length > 0) await this.ports.store.retire(gone);
	}

	/** Ends what dead owners left running. Answers the processes killed. */
	async sweep(): Promise<number> {
		const { store, owner } = this.ports;
		const liveness = this.ports.liveness ?? ownerLiveness;
		let saved: SavedProcess[];
		try {
			saved = await store.read();
		} catch {
			return 0;
		}
		const verdicts = new Map<string, Promise<Liveness>>();
		const stale: SavedProcess[] = [];
		for (const record of saved) {
			if (record.owner.ownerId === owner.ownerId) continue;
			const key = `${record.owner.ownerId}.${numberText(record.owner.generation)}`;
			const verdict = verdicts.get(key) ?? liveness(record.owner).catch((): Liveness => "unknown");
			verdicts.set(key, verdict);
			if ((await verdict) === "dead") stale.push(record);
		}
		const { gone, killed } = await this.ended(stale);
		if (gone.length > 0) await store.retire(gone);
		return killed;
	}

	/** Kills what the finder sees, then looks again. A record still seen stays. */
	private async ended(records: readonly SavedProcess[]): Promise<{ gone: SavedProcess[]; killed: number }> {
		const { finder } = this.ports;
		if (finder === null || records.length === 0) return { gone: [...records], killed: 0 };
		const found = await finder.find(records).catch(() => null);
		if (found === null) return { gone: [], killed: 0 };
		const killed = found.kill.length;
		for (const pid of found.kill) finder.kill(pid);
		// Nothing killed: the first look stands.
		const left = killed === 0 ? found : await finder.find(records).catch(() => null);
		if (left === null) return { gone: [], killed };
		const running = new Set(left.keep.map((each) => each.marker));
		return { gone: records.filter((each) => !running.has(each.marker)), killed };
	}
}
