// The model registry port.

import type { ModelRow, StoredRegistry, TestRecord } from "./shapes/model";

////////////////////////////////
//  Interfaces & Types

/** Rows and the stored registry. */
export interface ModelRegistry {
	rows: () => readonly ModelRow[];
	/** Records, added keys and hidden keys. */
	stored: () => StoredRegistry;
	/** Writes one record; null when written, else why not. Rejects if cancelled before its turn to write. */
	record: (entry: string, id: string, record: TestRecord, signal: AbortSignal) => Promise<string | null>;
	/** Told when rows or the stored registry changed; the result unsubscribes. */
	onChange: (listener: () => void) => () => void;
}
