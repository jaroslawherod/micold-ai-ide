// The orchestrator API over `/api/ws` (#1732, contracts/ws-protocol.md). It owns the wire protocol:
// one `subscribe` per connection (a resume from `{epoch, seq}` after a drop, a fresh snapshot after
// `resync_needed`), a ping every 20 s with a 40 s silence deadline, and the connection state the
// banner shows, with the backoff the `ConnectionManager` uses. The position (`epoch`, `lastSeq`) lives
// in memory only (FR-016). The browser is reached through `Transport` and time through `Clock`.
import {
  ApiError,
  type ApiErrorCode,
  type Clock,
  type ConnectionOptions,
  type Handle,
  type LocationRef,
  type NewSessionKind,
  type OrchestratorApi,
  type SessionRef,
  type TerminalEvent,
  type TerminalHandle,
  type TerminalPosition,
  type TerminalRef,
  type Transport,
  type Unsubscribe,
} from "../api";
import { DEFAULT_MAX_ATTEMPTS, retryDelay } from "../connection/backoff";
import type * as Wire from "../generated/client-api";
import { applyChanges } from "../order";
import { decodeBase64, encodeBase64 } from "../terminalBytes";
import { sessionId, type Change, type ConnectionState, type DaemonId, type SessionId, type Snapshot } from "../types";
import { changeFromWire, snapshotFromWire } from "../wire";

export interface RealOptions extends ConnectionOptions {
  /** Ping interval; 20 s (R7). */
  pingMs: number;
  /** Silence after which the connection is dead; 40 s (R7). */
  deadMs: number;
}

export const REAL_DEFAULTS: Omit<RealOptions, "random"> = {
  baseMs: 500,
  maxMs: 15_000,
  requestTimeoutMs: 10_000,
  maxAttempts: DEFAULT_MAX_ATTEMPTS,
  pingMs: 20_000,
  deadMs: 40_000,
};

const MAX_TRACKED_TERMINAL_REQUESTS = 1024;

/** One open terminal stream's listeners. */
interface TerminalStream {
  session: string;
  listeners: Set<(e: TerminalEvent) => void>;
}

interface Pending {
  resolve(message: Wire.ServerMessage): void;
  reject(err: ApiError): void;
  timer: Handle;
}

export class RealOrchestratorApi implements OrchestratorApi {
  private state: ConnectionState = { kind: "connecting" };
  private started = false;
  private stateListeners = new Set<(s: ConnectionState) => void>();
  private batchListeners = new Set<{ since: number; cb: (changes: Change[]) => void }>();
  private snapshotListeners = new Set<(s: Snapshot) => void>();
  private waiters: { resolve(s: Snapshot): void; reject(e: ApiError): void }[] = [];
  private pending = new Map<number, Pending>();
  /** Open terminal streams by session id; one per session per socket. */
  private terminals = new Map<string, TerminalStream>();
  /** Fire-and-forget request ids whose refusal goes to a terminal stream. */
  private terminalRequests = new Map<number, TerminalStream>();
  private snapshot: Snapshot | null = null;
  private epoch: number | null = null;
  private lastSeq = 0;
  private nextId = 1;
  private attempt = 0;
  private lastRx = 0;
  private retryTimer: Handle | undefined;
  private pingTimer: Handle | undefined;
  private readonly options: RealOptions;

  constructor(
    private readonly transport: Transport,
    private readonly clock: Clock,
    options: Partial<RealOptions> = {},
  ) {
    this.options = { ...REAL_DEFAULTS, random: Math.random, ...options };
    transport.onOpen(() => this.handleOpen());
    transport.onClose((info) => this.handleClose(info.fatal === true));
    transport.onMessage((raw) => this.handleMessage(raw));
    transport.onVisible?.(() => this.handleVisible());
  }

  readonly connection = {
    get: (): ConnectionState => this.state,
    subscribe: (cb: (s: ConnectionState) => void): Unsubscribe => {
      this.stateListeners.add(cb);
      return () => this.stateListeners.delete(cb);
    },
  };

  /** Opens the connection; idempotent. The first read or subscription calls it. */
  start(): void {
    if (this.started) return;
    this.started = true;
    this.setState({ kind: "connecting" });
    this.transport.open();
  }

  getSnapshot(): Promise<Snapshot> {
    this.start();
    if (this.snapshot) return Promise.resolve(this.snapshot);
    if (this.state.kind === "offline") return Promise.reject(new ApiError("unavailable"));
    return new Promise((resolve, reject) => this.waiters.push({ resolve, reject }));
  }

  subscribe(sinceSeq: number, onBatch: (changes: Change[]) => void): Unsubscribe {
    this.start();
    const entry = { since: sinceSeq, cb: onBatch };
    this.batchListeners.add(entry);
    return () => this.batchListeners.delete(entry);
  }

  onSnapshot(cb: (snapshot: Snapshot) => void): Unsubscribe {
    this.snapshotListeners.add(cb);
    return () => this.snapshotListeners.delete(cb);
  }

  async readSession(ref: SessionRef): Promise<Wire.ContentEntry[]> {
    this.start();
    const reply = await this.request({ type: "read_session", daemon: ref.daemon, project: ref.project, session: ref.session });
    if (reply.type !== "session_content") throw new ApiError("internal");
    return reply.entries;
  }

  async listProviders(daemon: DaemonId): Promise<string[]> {
    const reply = await this.request({ type: "list_providers", daemon });
    if (reply.type !== "providers") throw new ApiError("internal");
    return reply.rows;
  }

  async createSession(where: LocationRef, kind: NewSessionKind): Promise<SessionId> {
    const reply = await this.request({ type: "create_session", daemon: where.daemon, project: where.project, location: where.location, kind });
    if (reply.type !== "session_created") throw new ApiError("internal");
    return sessionId(reply.session);
  }

  async endSession(ref: TerminalRef): Promise<void> {
    const reply = await this.request({ type: "end_session", daemon: ref.daemon, session: ref.session });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  async renameSession(ref: TerminalRef, name: string | null): Promise<void> {
    const reply = await this.request({ type: "rename_session", daemon: ref.daemon, session: ref.session, name });
    if (reply.type !== "ok") throw new ApiError("internal");
  }

  openTerminal(ref: TerminalRef, from?: TerminalPosition): TerminalHandle {
    this.start();
    const stream: TerminalStream = { session: ref.session, listeners: new Set() };
    const fire = (body: Record<string, unknown>) => {
      if (this.terminals.get(ref.session) !== stream) return;
      this.terminalRequests.set(this.send(body), stream);
      // A refusal answers soon after its request: keep only the recent ids.
      if (this.terminalRequests.size > MAX_TRACKED_TERMINAL_REQUESTS) this.terminalRequests.delete(this.terminalRequests.keys().next().value!);
    };
    if (this.state.kind === "connected") {
      // One stream per session per socket: an older one for this session ends here.
      const replaced = this.terminals.get(ref.session);
      this.terminals.set(ref.session, stream);
      if (replaced) {
        this.dropTerminal(replaced);
        this.emit(replaced, { type: "disconnected" });
      }
      fire(from ? { type: "open_terminal", daemon: ref.daemon, session: ref.session, from } : { type: "open_terminal", daemon: ref.daemon, session: ref.session });
    } else {
      // Not connected: the stream is over before it starts; the caller opens again once connected.
      queueMicrotask(() => this.emit(stream, { type: "disconnected" }));
    }
    return {
      write: (data, serial) => fire({ type: "terminal_input", session: ref.session, serial, data: encodeBase64(data) }),
      resize: (cols, rows) => fire({ type: "terminal_resize", session: ref.session, cols, rows }),
      close: () => {
        if (this.terminals.get(ref.session) !== stream) return;
        this.send({ type: "close_terminal", session: ref.session });
        this.dropTerminal(stream);
      },
      onOutput: (cb) => {
        stream.listeners.add(cb);
        return () => stream.listeners.delete(cb);
      },
    };
  }

  /** The user's retry from `offline`. */
  retry(): void {
    if (!this.started || this.state.kind !== "offline") return;
    this.attempt = 0;
    this.setState({ kind: "connecting" });
    this.transport.open();
  }

  stop(): void {
    this.started = false;
    this.cancelTimers();
    this.transport.close();
    this.failAll();
    this.disconnectTerminals();
    this.setState({ kind: "offline" });
  }

  private handleOpen(): void {
    this.lastRx = this.clock.now();
    const since = this.epoch === null ? undefined : { epoch: this.epoch, seq: this.lastSeq };
    this.send(since ? { type: "subscribe", since } : { type: "subscribe" });
    this.schedulePing();
  }

  private handleClose(fatal: boolean): void {
    this.cancelTimers();
    this.failAll(false);
    this.disconnectTerminals();
    if (fatal) {
      this.goOffline();
      return;
    }
    this.attempt += 1;
    if (this.attempt > (this.options.maxAttempts ?? DEFAULT_MAX_ATTEMPTS)) {
      this.goOffline();
      return;
    }
    this.setState({ kind: "reconnecting", attempt: this.attempt });
    this.retryTimer = this.clock.setTimeout(() => {
      this.retryTimer = undefined;
      this.transport.open();
    }, retryDelay(this.attempt, this.options));
  }

  /** Back in the foreground: a connection whose last word is older than a ping interval is suspect (R6). */
  private handleVisible(): void {
    if (!this.started) return;
    if (this.state.kind === "reconnecting") {
      // Waiting out a backoff: shorten the wait, keep the attempt count (the backoff stays honest).
      if (this.retryTimer === undefined) return;
      this.clock.clear(this.retryTimer);
      this.retryTimer = undefined;
      this.transport.open();
      return;
    }
    const stale = this.state.kind === "connected" && this.clock.now() - this.lastRx >= this.options.pingMs;
    if (!stale) return;
    this.cancelTimers();
    this.failAll(false);
    this.disconnectTerminals();
    this.transport.close();
    this.attempt = 1;
    this.setState({ kind: "reconnecting", attempt: 1 });
    this.transport.open();
  }

  private goOffline(): void {
    this.setState({ kind: "offline" });
    this.failAll();
  }

  private schedulePing(): void {
    this.pingTimer = this.clock.setTimeout(() => {
      if (this.clock.now() - this.lastRx >= this.options.deadMs) {
        this.transport.close();
        this.handleClose(false);
        return;
      }
      this.send({ type: "ping" });
      this.schedulePing();
    }, this.options.pingMs);
  }

  private handleMessage(raw: string): void {
    this.lastRx = this.clock.now();
    let message: Wire.ServerMessage;
    try {
      message = JSON.parse(raw) as Wire.ServerMessage;
    } catch {
      return;
    }
    if (typeof message !== "object" || message === null) return;
    switch (message.type) {
      case "subscribed":
        this.handleSubscribed(message);
        return;
      case "changes":
        this.handleChanges(message.changes);
        return;
      case "resync_needed":
        // Our position is not servable: forget it and ask for a whole snapshot (US2 scenario 2).
        this.epoch = null;
        this.send({ type: "subscribe" });
        return;
      case "terminal_opened":
        this.toTerminal(message.session, { type: "opened", epoch: message.epoch, start: message.start, pos: message.pos });
        return;
      case "terminal_output":
        this.toTerminal(message.session, { type: "output", epoch: message.epoch, pos: message.pos, data: decodeBase64(message.data) });
        return;
      case "terminal_gap":
        this.toTerminal(message.session, { type: "gap", epoch: message.epoch, from: message.from, to: message.to });
        return;
      case "terminal_reset":
        this.toTerminal(message.session, { type: "reset", epoch: message.epoch, pos: message.pos });
        return;
      case "terminal_ended":
        this.toTerminal(message.session, { type: "ended", exitStatus: message.exit_status ?? null });
        return;
      default: {
        if (typeof message.id !== "number") return;
        const stream = this.terminalRequests.get(message.id);
        if (stream && message.type === "error") {
          this.terminalRequests.delete(message.id);
          this.emit(stream, { type: "refused", reason: message.reason ?? message.code });
          return;
        }
        this.settle(message.id, message);
      }
    }
  }

  private handleSubscribed(message: Extract<Wire.ServerMessage, { type: "subscribed" }>): void {
    this.attempt = 0;
    this.epoch = message.epoch;
    if (this.state.kind !== "connected") this.setState({ kind: "connected" });
    if (!message.snapshot) return;
    const replaced = this.snapshot !== null;
    this.snapshot = snapshotFromWire(message.snapshot);
    this.lastSeq = message.snapshot.seq;
    // A new snapshot may start a new epoch whose seq restarts lower: listeners follow from it.
    for (const entry of this.batchListeners) entry.since = this.lastSeq;
    for (const w of this.waiters.splice(0)) w.resolve(this.snapshot);
    if (replaced) for (const cb of this.snapshotListeners) cb(this.snapshot);
  }

  private handleChanges(wire: Wire.Change[]): void {
    const fresh = wire.filter((c) => c.seq > this.lastSeq).map(changeFromWire);
    if (fresh.length === 0) return;
    this.lastSeq = fresh[fresh.length - 1]!.seq;
    if (this.snapshot) this.snapshot = applyChanges(this.snapshot, fresh);
    for (const { since, cb } of [...this.batchListeners]) {
      const batch = fresh.filter((c) => c.seq > since);
      if (batch.length > 0) cb(batch);
    }
  }

  private toTerminal(session: string, event: TerminalEvent): void {
    const stream = this.terminals.get(session);
    if (stream) this.emit(stream, event);
  }

  private emit(stream: TerminalStream, event: TerminalEvent): void {
    for (const cb of [...stream.listeners]) cb(event);
  }

  private dropTerminal(stream: TerminalStream): void {
    if (this.terminals.get(stream.session) === stream) this.terminals.delete(stream.session);
    for (const [id, s] of this.terminalRequests) if (s === stream) this.terminalRequests.delete(id);
  }

  /** The socket is gone: every open stream ends with `disconnected`. */
  private disconnectTerminals(): void {
    const streams = [...this.terminals.values()];
    this.terminals.clear();
    this.terminalRequests.clear();
    for (const stream of streams) this.emit(stream, { type: "disconnected" });
  }

  private send(body: Record<string, unknown>): number {
    const id = this.nextId++;
    this.transport.send(JSON.stringify({ id, ...body }));
    return id;
  }

  private request(body: Record<string, unknown>): Promise<Wire.ServerMessage> {
    if (this.state.kind !== "connected") return Promise.reject(new ApiError("unavailable"));
    return new Promise((resolve, reject) => {
      const id = this.send(body);
      const timer = this.clock.setTimeout(() => this.settle(id, undefined, "timeout"), this.options.requestTimeoutMs);
      this.pending.set(id, { resolve, reject, timer });
    });
  }

  private settle(id: number, message?: Wire.ServerMessage, failure?: ApiErrorCode): void {
    const p = this.pending.get(id);
    if (!p) return;
    this.pending.delete(id);
    this.clock.clear(p.timer);
    if (message?.type === "error") p.reject(new ApiError(message.code, message.reason ?? undefined));
    else if (failure || !message) p.reject(new ApiError(failure ?? "unavailable"));
    else p.resolve(message);
  }

  /** Fails requests in flight; with `waiters`, the reads waiting for a first snapshot too. */
  private failAll(waiters = true): void {
    for (const id of [...this.pending.keys()]) this.settle(id, undefined, "unavailable");
    if (waiters) for (const w of this.waiters.splice(0)) w.reject(new ApiError("unavailable"));
  }

  private cancelTimers(): void {
    for (const h of [this.retryTimer, this.pingTimer]) if (h !== undefined) this.clock.clear(h);
    this.retryTimer = this.pingTimer = undefined;
  }

  private setState(next: ConnectionState): void {
    this.state = next;
    for (const cb of this.stateListeners) cb(next);
  }
}
