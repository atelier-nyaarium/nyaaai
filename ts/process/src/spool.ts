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
	/** A line lost its start and its end has not come: the rest of it is dropped as it comes. */
	private cut = false;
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

	/** Lines dropped, each whole. The kept text starts at the next. */
	get droppedLines(): number {
		return this.shedFeeds + (this.cut ? 1 : 0);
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

	/** Drops the head past the cap, then the rest of the line that cut. A line longer than the cap is dropped whole. */
	private shed(): void {
		if (this.cut) this.cut = !this.dropLine();
		const over = this.to - this.from - this.capBytes;
		if (over <= 0 || this.drop(over) === LINE_FEED) return;
		this.cut = !this.dropLine();
	}

	/** Drops through the first line feed kept, or everything when none is. True when one was. */
	private dropLine(): boolean {
		const rest = this.throughFeed();
		this.drop(rest ?? this.to - this.from);
		return rest !== undefined;
	}

	/** Drops `count` bytes from the head, up to a character's end. Answers the last one dropped. */
	private drop(count: number): number | undefined {
		let left = count;
		let last: number | undefined;
		while (left > 0) {
			const head = this.chunks[0];
			if (head === undefined) break;
			const cut = head.bytes.length <= left ? head.bytes.length : startFrom(head.bytes, left);
			this.shedFeeds += lineFeeds(head.bytes.subarray(0, cut));
			last = head.bytes[cut - 1];
			if (cut === head.bytes.length) this.chunks.shift();
			else head.bytes = head.bytes.subarray(cut);
			this.from += cut;
			left -= cut;
		}
		return last;
	}

	/** Bytes up to and with the first line feed kept. */
	private throughFeed(): number | undefined {
		let count = 0;
		for (const { bytes } of this.chunks) {
			const at = bytes.indexOf(LINE_FEED);
			if (at >= 0) return count + at + 1;
			count += bytes.length;
		}
		return undefined;
	}
}

////////////////////////////////
//  Functions

/** A read's text, streams merged. */
export const textOf = (read: SpoolRead): string => read.parts.map((part) => part.text).join("");
