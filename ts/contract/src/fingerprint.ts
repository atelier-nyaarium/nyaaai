// A stable fingerprint of text. For comparing, never for secrets.

////////////////////////////////
//  Constants

const OFFSET = 0xcbf29ce484222325n;
const PRIME = 0x100000001b3n;
const UTF8 = new TextEncoder();

////////////////////////////////
//  Functions & Helpers

/** 64-bit FNV-1a of length-prefixed UTF-8 parts, as 16 hex digits. */
export function fingerprint(parts: readonly string[]): string {
	let hash = OFFSET;
	const feed = (bytes: Uint8Array) => {
		for (const byte of bytes) hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * PRIME);
	};
	for (const part of parts) {
		const bytes = UTF8.encode(part);
		feed(UTF8.encode(`${bytes.length}:`));
		feed(bytes);
	}
	return hash.toString(16).padStart(16, "0");
}
