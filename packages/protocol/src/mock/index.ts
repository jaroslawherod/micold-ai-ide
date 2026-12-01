// The mock orchestrator and auth service (FR-005), for dev, tests and the Playwright harness only.
// The production export must never contain this module: the bundle check (scripts/client/
// bundle-check.mjs) fails on the sentinel below.
import { createAuthSession, type Api, type AuthSession, type ContentEntry, type TerminalEvent, type TranscriptEvent, type Unsubscribe } from "../api";
import { sessionId as toSessionId, type SessionId } from "../types";
import type { AuthProvider, Change, ConnectionState, Snapshot } from "../types";
import { applyChanges } from "../order";
import { buildFixture, mockContent } from "./fixture";

export const MOCK_SENTINEL = "__MICOLD_MOCK__";

type ChangeInput = Change extends infer C ? (C extends Change ? Omit<C, "seq"> : never) : never;

export interface MockControl {
  pushChange(change: ChangeInput): void;
  pushBatch(changes: ChangeInput[]): void;
  setProviders(providers: AuthProvider[]): void;
  setSignInOutcome(outcome: "ok" | "refused" | "cancelled"): void;
  expireSession(): void;
  dropConnection(): void;
  goOffline(): void;
  restoreConnection(): void;
}

const DEFAULT_PROVIDERS: AuthProvider[] = [
  { id: "github", name: "GitHub", configured: true },
  { id: "google", name: "Google", configured: true },
  { id: "gitlab", name: "GitLab", configured: false },
];

let tokenCounter = 0;

export function createMockApi(): { api: Api; control: MockControl } {
  // Used at runtime, so no minifier can drop the string the bundle check looks for.
  (globalThis as Record<string, unknown>)[MOCK_SENTINEL] = true;
  let snap = buildFixture();
  const log: Change[] = [];
  const feeds = new Set<(b: Change[]) => void>();
  const connListeners = new Set<(s: ConnectionState) => void>();
  const lostListeners = new Set<() => void>();
  let connection: ConnectionState = { kind: "connected" };
  let providers = DEFAULT_PROVIDERS.map((p) => ({ ...p }));
  let outcome: "ok" | "refused" | "cancelled" = "ok";
  let session: AuthSession | null = null;
  let created = 0;
  // The echo terminal: every session's output so far, and its open streams' listeners.
  const output = new Map<SessionId, Uint8Array[]>();
  const terminals = new Map<SessionId, Set<(e: TerminalEvent) => void>>();
  const emit = (id: SessionId, e: TerminalEvent) => {
    for (const cb of [...(terminals.get(id) ?? [])]) cb(e);
  };
  const append = (id: SessionId, data: Uint8Array) => {
    const chunks = output.get(id) ?? [];
    const pos = chunks.reduce((n, c) => n + c.length, 0);
    output.set(id, [...chunks, data]);
    emit(id, { type: "output", epoch: 1, pos, data });
  };
  // The echo agent: each structured session's transcript, and its open transcripts' listeners.
  const transcripts = new Map<SessionId, ContentEntry[]>();
  const followers = new Map<SessionId, Set<(e: TranscriptEvent) => void>>();
  const transcriptOf = (id: SessionId) => transcripts.get(id) ?? mockContent(id);
  const tell = (id: SessionId, e: TranscriptEvent) => {
    for (const cb of [...(followers.get(id) ?? [])]) cb(e);
  };
  const echo = (data: Uint8Array) => new TextEncoder().encode(new TextDecoder().decode(data).replace(/\r/g, "\r\n"));

  const setConnection = (s: ConnectionState) => {
    connection = s;
    for (const cb of connListeners) cb(s);
  };
  const listen = <T>(set: Set<T>, cb: T): Unsubscribe => {
    set.add(cb);
    return () => set.delete(cb);
  };
  const pushBatch = (inputs: ChangeInput[]) => {
    const batch = inputs.map((c, i) => ({ ...c, seq: snap.seq + 1 + i }) as Change);
    snap = applyChanges(snap, batch);
    log.push(...batch);
    for (const cb of feeds) cb(batch);
  };

  const api: Api = {
    orchestrator: {
      getSnapshot: async () => JSON.parse(JSON.stringify(snap)) as Snapshot,
      subscribe(sinceSeq, onBatch) {
        const missed = log.filter((c) => c.seq > sinceSeq);
        if (missed.length) onBatch(missed);
        return listen(feeds, onBatch);
      },
      onSnapshot: () => () => undefined,
      readSession: async (ref) => (snap.sessions.some((s) => s.id === ref.session) ? mockContent(ref.session) : []),
      retry: () => setConnection({ kind: "connected" }),
      listProviders: async () => ["claude_code", "codex"],
      async createSession(where, kind) {
        created += 1;
        const id = toSessionId(`new-${created}`);
        const name = kind === "terminal" ? `terminal ${created}` : `${kind.provider} ${created}`;
        pushBatch([{ kind: "upsert", entity: { type: "session", value: { id, locationId: where.location, name, kind: kind === "terminal" ? "terminal" : "structured", state: "idle" } } }]);
        return id;
      },
      async endSession(ref) {
        emit(ref.session, { type: "ended", exitStatus: 0 });
        terminals.delete(ref.session);
        output.delete(ref.session);
        tell(ref.session, { type: "closed" });
        followers.delete(ref.session);
        transcripts.delete(ref.session);
        if (snap.sessions.some((s) => s.id === ref.session)) pushBatch([{ kind: "remove", entity: { type: "session", id: ref.session } }]);
      },
      async renameSession(ref, name) {
        const found = snap.sessions.find((s) => s.id === ref.session);
        if (!found) return;
        const { displayName: _old, ...rest } = found;
        const value = name ? { ...rest, displayName: name } : rest;
        pushBatch([{ kind: "upsert", entity: { type: "session", value } }]);
      },
      openTerminal(ref, from) {
        const listeners = new Set<(e: TerminalEvent) => void>();
        const stream = (e: TerminalEvent) => {
          for (const cb of [...listeners]) cb(e);
        };
        terminals.set(ref.session, new Set([stream]));
        queueMicrotask(() => {
          const startAt = from?.epoch === 1 ? from.pos : 0;
          stream({ type: "opened", epoch: 1, start: 0, pos: startAt });
          let pos = 0;
          for (const data of output.get(ref.session) ?? []) {
            if (pos + data.length > startAt) stream({ type: "output", epoch: 1, pos: Math.max(pos, startAt), data: data.subarray(Math.max(0, startAt - pos)) });
            pos += data.length;
          }
        });
        return {
          write: (data) => append(ref.session, echo(data)),
          resize: () => undefined,
          close: () => {
            if (terminals.get(ref.session)?.has(stream)) terminals.delete(ref.session);
          },
          onOutput: (cb) => listen(listeners, cb),
        };
      },
      openTranscript(ref) {
        const listeners = new Set<(e: TranscriptEvent) => void>();
        const follower = (e: TranscriptEvent) => {
          for (const cb of [...listeners]) cb(e);
        };
        followers.set(ref.session, new Set([...(followers.get(ref.session) ?? []), follower]));
        queueMicrotask(() => {
          if (!snap.sessions.some((s) => s.id === ref.session)) follower({ type: "refused", reason: "not_found" });
          else follower({ type: "opened", entries: transcriptOf(ref.session) });
        });
        return {
          close: () => followers.get(ref.session)?.delete(follower),
          onEvent: (cb) => listen(listeners, cb),
        };
      },
      async sendPrompt(ref, text) {
        const held = transcriptOf(ref.session);
        const seq = (held.at(-1)?.seq ?? 0) + 1;
        const added: ContentEntry[] = [
          { seq, role: "user", kind: "text", text },
          { seq: seq + 1, role: "assistant", kind: "text", text: `Echo: ${text}` },
        ];
        transcripts.set(ref.session, [...held, ...added]);
        queueMicrotask(() => tell(ref.session, { type: "entries", entries: added }));
      },
      connection: { get: () => connection, subscribe: (cb) => listen(connListeners, cb) },
    },
    auth: {
      listProviders: async () => providers.map((p) => ({ ...p })),
      async signIn(providerId) {
        const provider = providers.find((p) => p.id === providerId && p.configured);
        if (!provider || outcome === "refused") return { failure: "refused" };
        if (outcome === "cancelled") return { failure: "cancelled" };
        tokenCounter += 1;
        session = createAuthSession(`mock-token-${tokenCounter}-${Math.random().toString(36).slice(2)}`, { name: "Mock User" });
        return session;
      },
      currentSession: () => session,
      signOut: async () => {
        session = null;
      },
      onSessionLost: (cb) => listen(lostListeners, cb),
    },
  };

  const control: MockControl = {
    pushChange: (c) => pushBatch([c]),
    pushBatch,
    setProviders: (next) => {
      providers = next.map((p) => ({ ...p }));
    },
    setSignInOutcome: (next) => {
      outcome = next;
    },
    expireSession: () => {
      session = null;
      for (const cb of lostListeners) cb();
    },
    dropConnection: () => setConnection({ kind: "reconnecting", attempt: connection.kind === "reconnecting" ? connection.attempt + 1 : 1 }),
    goOffline: () => setConnection({ kind: "offline" }),
    restoreConnection: () => setConnection({ kind: "connected" }),
  };
  return { api, control };
}
export { buildFixture } from "./fixture";
