import { DaemonError, type DaemonRef, type Session, warmupFailed } from "@example/indexer-client";
import type { IndexStatus } from "@example/indexer-protocol";
import { type FolderState, isBusy, type LiveState, sameState, stateFromStatus } from "./folderState";
import { type ConnectMode, describeError, isCrashed, isNotRunning, isStarting, type IndexerPort } from "./port";

////////////////////////////////
//  Interfaces & Types

export interface FolderSessionOptions {
	workspaceRoot: string;
	port: IndexerPort;
	onChange: (state: FolderState) => void;
	log: (message: string) => void;
	pollMs?: number;
	/** Poll interval for watched ready folders. */
	watchMs?: number;
	/** Poll interval for unwatched ready or idle folders. */
	heartbeatMs?: number;
	/** Injectable timer-free scheduler. */
	schedule?: (run: () => void, ms: number) => { cancel(): void };
	/** Injectable clock, for crash restarts. */
	now?: () => number;
}

interface Connecting {
	kind: "connecting";
	mode: ConnectMode;
	abort: AbortController;
	done: Promise<Session | null>;
}

/** Only current attempt advances lifecycle. */
type Lifecycle =
	| { kind: "detached" }
	| Connecting
	| { kind: "connected"; mode: ConnectMode; session: Session }
	| { kind: "disposed" };

/** A busy daemon, one that stopped, or one that died. */
type Loss = "busy" | "gone" | "crashed";

interface Recovery {
	/** Losses since the last answer. */
	tries: number;
	/** Consecutive `gone` losses. */
	gone: number;
	last: LiveState;
}

////////////////////////////////
//  Constants

const POLL_MS = 1_000;
const WATCH_MS = 2_000;
/** A daemon stopped or started elsewhere shows within this. */
const HEARTBEAT_MS = 15_000;
/** Waits between reconnects; the last repeats. */
const RECONNECT_MS = [1_000, 2_000, 4_000, 8_000, 15_000, 30_000];
/** Attaches retried before a lockless daemon reads stopped; a handover leaves no lock briefly. */
const STOP_CONFIRMS = 2;
/** A second crash within this fails instead of restarting. */
const CRASH_WINDOW_MS = 120_000;

const IDLE: LiveState = { kind: "idle" };
const STOPPED: LiveState = { kind: "stopped" };
const OLDER: LiveState = { kind: "stopped", older: true };

const BUSY = new Set<DaemonError["cause"]>(["requestTimeout", "connectionLost", "closed"]);

////////////////////////////////
//  Functions & Helpers

function realSchedule(run: () => void, ms: number): { cancel(): void } {
	const timer = setTimeout(run, ms);
	timer.unref?.();
	return { cancel: () => clearTimeout(timer) };
}

/** Null is permanent. */
function lossOf(error: unknown): Loss | null {
	if (!(error instanceof DaemonError)) return null;
	if (error.cause === "notRunning") return error.stale ? "crashed" : "gone";
	// A retiring daemon answers `stopping`.
	return error.code === "stopping" || BUSY.has(error.cause) ? "busy" : null;
}

/** What the owner reads; the log keeps the daemon's words. */
function lossText(error: unknown): string {
	if (!(error instanceof DaemonError)) return describeError(error);
	if (error.cause === "notRunning") return "the indexer stopped";
	if (error.code === "stopping") return "the indexer is handing over to a new daemon";
	if (error.cause === "requestTimeout") return "the indexer is not answering";
	return "the connection to the indexer dropped";
}

/** Open attaches. Indexing starts. */
export class FolderSession {
	readonly workspaceRoot: string;
	private readonly options: FolderSessionOptions;
	private life: Lifecycle = { kind: "detached" };
	private poll: { cancel(): void } | null = null;
	private current: FolderState = { kind: "idle" };
	private failedDaemon: DaemonRef | null = null;
	private recovery: Recovery | null = null;
	private restartedAt: number | null = null;
	private watched = false;
	private asks = 0;

	constructor(options: FolderSessionOptions) {
		this.options = options;
		this.workspaceRoot = options.workspaceRoot;
	}

	get state(): FolderState {
		return this.current;
	}

	/** Null until connected. */
	get connected(): Session | null {
		return this.life.kind === "connected" ? this.life.session : null;
	}

	/** Attaches without starting daemon. */
	async attach(): Promise<void> {
		const session = await this.session("attach");
		if (session !== null) await this.report(session, session.indexStatus({}));
	}

	/** Detached resting sessions only. Never starts a daemon. */
	async reattach(): Promise<void> {
		if (this.life.kind === "detached" && this.resting()) await this.attach();
	}

	/** Starts the daemon when none runs. */
	async index(): Promise<void> {
		const session = await this.session("start");
		if (session !== null) await this.report(session, session.indexWorkspace({}));
	}

	/** Stops the daemon on purpose; it reads stopped until started. */
	async stop(): Promise<void> {
		const life = this.life;
		const session = life.kind === "connecting" ? await life.done : life.kind === "connected" ? life.session : null;
		if (session === null || !this.holds(session)) return;
		this.poll?.cancel();
		this.poll = null;
		this.recovery = null;
		this.life = { kind: "detached" };
		let failed: unknown = null;
		try {
			await session.stopDaemon();
		} catch (error) {
			failed = error;
		}
		// A start since then owns the folder.
		if (this.life.kind !== "detached") return;
		if (failed !== null) return this.fail(failed);
		this.rest();
	}

	async restartDaemon(): Promise<void> {
		await this.stop();
		if (this.current.kind !== "failed") await this.index();
	}

	/** Reconnects now, or restarts the failed daemon, never its replacement. */
	async retry(): Promise<void> {
		if (this.current.kind === "reconnecting") {
			this.poll?.cancel();
			this.poll = null;
			return this.reconnect();
		}
		if (this.current.kind !== "failed") return;
		const failed = this.failedDaemon;
		this.failedDaemon = null;
		this.restartedAt = null;
		const life = this.life;
		if (failed !== null && life.kind === "connected") {
			this.life = { kind: "detached" };
			this.set({ kind: "starting", waitingFor: "the daemon to restart" });
			try {
				await life.session.stopDaemon(failed);
			} catch (error) {
				return this.fail(error);
			}
		}
		this.set(IDLE);
		await this.index();
	}

	/** While on, a ready folder polls its status at `watchMs`; off, at the heartbeat. */
	watch(on: boolean): void {
		if (this.watched === on) return;
		this.watched = on;
		const life = this.life;
		// Reconnects keep their backoff.
		if (life.kind !== "connected" || this.recovery !== null) return;
		if (on) void this.report(life.session, life.session.indexStatus({}));
		else if (!isBusy(this.current)) this.schedule(life.session, this.heartbeatMs);
	}

	refresh(): void {
		const life = this.life;
		if (life.kind === "connected") void this.report(life.session, life.session.indexStatus({}));
	}

	/** Leaves the daemon running. */
	dispose(): void {
		const life = this.life;
		this.life = { kind: "disposed" };
		this.poll?.cancel();
		this.poll = null;
		if (life.kind === "connecting") life.abort.abort();
		if (life.kind === "connected") life.session.close();
	}

	/** Start replaces attach-only sessions. Attach reuses either mode. */
	private async session(mode: ConnectMode): Promise<Session | null> {
		for (;;) {
			const life = this.life;
			if (life.kind === "disposed") return null;
			if (life.kind === "detached") return this.begin(mode);
			if (mode === "attach" || life.mode === "start") {
				return life.kind === "connected" ? life.session : life.done;
			}
			this.detach();
		}
	}

	private detach(): void {
		const life = this.life;
		if (life.kind === "connecting") life.abort.abort();
		if (life.kind === "connected") life.session.close();
		if (life.kind !== "disposed") this.life = { kind: "detached" };
	}

	private begin(mode: ConnectMode, restart = false): Promise<Session | null> {
		const life: Connecting = { kind: "connecting", mode, abort: new AbortController(), done: Promise.resolve(null) };
		this.life = life;
		const again = restart ? { restart: true as const } : {};
		if (mode === "start") this.set({ kind: "starting", waitingFor: null, ...again });
		life.done = this.options.port
			.connect(this.workspaceRoot, mode, life.abort.signal, (waitingFor) => {
				if (this.life === life) this.set({ kind: "starting", waitingFor, ...again });
			})
			.then(
				(session) => {
					if (this.life !== life) {
						session.close();
						return null;
					}
					this.life = { kind: "connected", mode, session };
					return session;
				},
				(error: unknown) => {
					if (this.life !== life) return null;
					this.life = { kind: "detached" };
					if (isNotRunning(error) && this.quiet()) this.rest(error);
					else this.lost(error);
					return null;
				},
			);
		return life.done;
	}

	private holds(session: Session): boolean {
		return this.life.kind === "connected" && this.life.session === session;
	}

	/** Only the latest ask reports, so a late reply never rolls the state back. */
	private async report(session: Session, asked: Promise<IndexStatus>): Promise<void> {
		const ask = ++this.asks;
		const current = () => this.holds(session) && ask === this.asks;
		let state: LiveState;
		try {
			state = stateFromStatus(await asked);
		} catch (error) {
			if (!current()) return;
			if (isStarting(error)) state = { kind: "starting", waitingFor: error.waitingFor ?? null };
			else if (isNotRunning(error) && this.quiet()) return this.rest(error);
			else return this.lost(error);
		}
		if (!current()) return;
		this.recovery = null;
		this.set(state);
		if (isBusy(state)) this.schedule(session, this.options.pollMs ?? POLL_MS);
		else if (this.watched && state.kind === "ready") this.schedule(session, this.options.watchMs ?? WATCH_MS);
		// The session reattaches on its own, so a daemon started elsewhere shows too.
		else this.schedule(session, this.heartbeatMs);
	}

	private get heartbeatMs(): number {
		return this.options.heartbeatMs ?? HEARTBEAT_MS;
	}

	private schedule(session: Session, ms: number): void {
		this.after(ms, () => {
			if (this.holds(session)) void this.report(session, session.indexStatus({}));
		});
	}

	/** A detached resting folder attaches once a daemon runs, never starting one. */
	private scheduleReattach(): void {
		this.after(this.heartbeatMs, () => void this.reattach());
	}

	private after(ms: number, run: () => void): void {
		const schedule = this.options.schedule ?? realSchedule;
		this.poll?.cancel();
		this.poll = schedule(() => {
			this.poll = null;
			run();
		}, ms);
	}

	private resting(): boolean {
		return this.current.kind === "idle" || this.current.kind === "stopped";
	}

	/** No daemon was known here. */
	private quiet(): boolean {
		return this.recovery === null && this.resting();
	}

	/** No daemon to reach: stopped over an index or an older live build, idle without one. */
	private rest(error?: unknown): void {
		if (this.life.kind === "disposed") return;
		this.recovery = null;
		this.detach();
		if (error instanceof DaemonError && error.older) this.set(OLDER);
		else this.set(this.options.port.stored(this.workspaceRoot) ? STOPPED : IDLE);
		this.scheduleReattach();
	}

	/** Keeps the last state shown and retries with backoff; a crash restarts; permanent errors fail. */
	private lost(error: unknown): void {
		const loss = lossOf(error);
		if (loss === null) return this.fail(error);
		if (this.life.kind === "disposed") return;
		if (loss === "crashed") return void this.recoverCrash(error);
		const prior = this.recovery;
		const current = this.current;
		const gone = loss === "gone" ? (prior?.gone ?? 0) + 1 : 0;
		if (gone > STOP_CONFIRMS) return this.rest(error);
		if (prior === null) this.options.log(`${this.workspaceRoot}: ${describeError(error)}; reconnecting`);
		const last = prior?.last ?? (current.kind === "failed" || current.kind === "reconnecting" ? IDLE : current);
		const tries = (prior?.tries ?? 0) + 1;
		this.recovery = { tries, gone, last };
		this.set({ kind: "reconnecting", last, reason: lossText(error) });
		const wait = RECONNECT_MS[Math.min(tries, RECONNECT_MS.length) - 1] as number;
		this.after(wait, () => void this.reconnect());
	}

	/** A daemon that died restarts, once within the crash window. */
	private async recoverCrash(error: unknown): Promise<void> {
		const now = (this.options.now ?? Date.now)();
		const again = this.restartedAt !== null && now - this.restartedAt < CRASH_WINDOW_MS;
		this.options.log(`${this.workspaceRoot}: ${describeError(error)}; the daemon ${again ? "died again" : "died"}`);
		if (again) {
			this.detach();
			return this.fail(new Error("The indexer stopped unexpectedly twice in two minutes; see the daemon log"));
		}
		this.restartedAt = now;
		this.recovery = null;
		this.poll?.cancel();
		this.poll = null;
		this.detach();
		const session = await this.begin("start", true);
		if (session !== null) await this.report(session, session.indexWorkspace({}));
	}

	private async reconnect(): Promise<void> {
		if (this.recovery !== null) return this.attach();
	}

	private fail(error: unknown): void {
		if (this.life.kind === "disposed") return;
		const reason = describeError(error);
		this.options.log(`${this.workspaceRoot}: ${reason}`);
		this.recovery = null;
		this.failedDaemon = error instanceof DaemonError && warmupFailed(error) ? (error.from ?? null) : null;
		this.set({ kind: "failed", reason });
	}

	/** Suppresses duplicate state notifications. */
	private set(state: FolderState): void {
		if (this.life.kind === "disposed" || sameState(this.current, state)) return;
		this.current = state;
		this.options.onChange(state);
	}
}
