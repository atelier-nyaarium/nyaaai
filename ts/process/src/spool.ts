// Capped process output, read by cursor.

////////////////////////////////
//  Interfaces & Types

export type Stream = "out" | "err";

export interface SpoolPart {
	stream: Stream;
	text: string;
}

export interface SpoolRead {
	/** Arrival order; one stream's neighbours joined. */
	parts: SpoolPart[];
	/** Offset past the last byte answered. */
	next: number;
	/** Bytes between the cursor and the first byte answered. */
	dropped: number;
}

/** Where a process's output goes. */
export interface Sink {
	push(stream: Stream, bytes: Uint8Array): void;
	finish(stream: Stream): void;
}

interface Chunk {
	stream: Stream;
	/** Whole characters. */
	bytes: Uint8Array;
}

////////////////////////////////
//  Constants

/** Every read holds a character. */
const MIN_READ = 4;

////////////////////////////////
//  Functions & Helpers

const follows = (byte: number | undefined): boolean => byte !== undefined && (byte & 0xc0) === 0x80;

/** First character start at or after `at`. */
function startFrom(bytes: Uint8Array, at: number): number {
	let start = at;
	while (follows(bytes[start])) start++;
	return start;
}

/** Last character start at or before `at`. */
function startUpTo(bytes: Uint8Array, at: number): number {
	let start = at;
	while (start > 0 && follows(bytes[start])) start--;
	return start;
}

const decoder = (): TextDecoder => new TextDecoder("utf-8", { ignoreBOM: true });

const LINE_FEED = 0x0a;

function lineFeeds(bytes: Uint8Array): number {
	let count = 0;
	for (const byte of bytes) if (byte === LINE_FEED) count++;
	return count;
}

////////////////////////////////
//  Classes

/** Offsets count stored bytes, from the first byte of output. Invalid bytes are stored as U+FFFD. */
export class Spool implements Sink {
	private readonly chunks: Chunk[] = [];
	private from = 0;
	private to = 0;
	private feeds = 0;
	private shedFeeds = 0;
	/** The last byte is no line feed. */
	private open = false;
	/** Each holds its stream's unfinished character. */
	private readonly decoders: Record<Stream, TextDecoder> = { out: decoder(), err: decoder() };
	private readonly encoder = new TextEncoder();
	private readonly whole = decoder();

	constructor(private readonly capBytes: number) {}

	/** Offset of the first kept byte. */
	get start(): number {
		return this.from;
	}

	/** Offset past the last byte. */
	get end(): number {
		return this.to;
	}

	/** Lines so far, an unfinished last one counted. */
	get lines(): number {
		return this.feeds + (this.open ? 1 : 0);
	}

	/** Whole lines among the dropped bytes. The first kept line is the next. */
	get droppedLines(): number {
		return this.shedFeeds;
	}

	push(stream: Stream, bytes: Uint8Array): void {
		this.add(stream, this.decoders[stream].decode(bytes, { stream: true }));
	}

	finish(stream: Stream): void {
		this.add(stream, this.decoders[stream].decode());
	}

	/** At least one character; never part of one. */
	read(cursor: number, maxBytes: number): SpoolRead {
		let at = Math.min(Math.max(cursor, this.from), this.to);
		let left = Math.max(maxBytes, MIN_READ);
		let first: number | undefined;
		const parts: SpoolPart[] = [];
		let offset = this.from;
		for (const { stream, bytes } of this.chunks) {
			const end = offset + bytes.length;
			if (end > at) {
				const begin = startFrom(bytes, at - offset);
				const most = Math.min(bytes.length, begin + left);
				const stop = most < bytes.length ? startUpTo(bytes, most) : most;
				if (stop > begin) {
					first ??= offset + begin;
					const text = this.whole.decode(bytes.subarray(begin, stop));
					const last = parts.at(-1);
					if (last?.stream === stream) last.text += text;
					else parts.push({ stream, text });
					left -= stop - begin;
				}
				at = offset + Math.max(begin, stop);
				if (stop < bytes.length) break;
			}
			offset = end;
		}
		return { parts, next: at, dropped: Math.max(0, (first ?? at) - cursor) };
	}

	private add(stream: Stream, text: string): void {
		if (text === "") return;
		const bytes = this.encoder.encode(text);
		this.chunks.push({ stream, bytes });
		this.to += bytes.length;
		this.feeds += lineFeeds(bytes);
		this.open = bytes[bytes.length - 1] !== LINE_FEED;
		this.shed();
	}

	/** Drops the head past the cap. */
	private shed(): void {
		let over = this.to - this.from - this.capBytes;
		while (over > 0) {
			const head = this.chunks[0];
			if (head === undefined) return;
			const cut = head.bytes.length <= over ? head.bytes.length : startFrom(head.bytes, over);
			this.shedFeeds += lineFeeds(head.bytes.subarray(0, cut));
			if (cut === head.bytes.length) this.chunks.shift();
			else head.bytes = head.bytes.subarray(cut);
			this.from += cut;
			over -= cut;
		}
	}
}

////////////////////////////////
//  Functions

/** A read's text, streams merged. */
export const textOf = (read: SpoolRead): string => read.parts.map((part) => part.text).join("");
