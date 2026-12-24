// The live terminals kept across session switches (#2198 FR-005). Opening a session pushes a route
// that mounts the content pane anew, so a terminal made in a view's effect is lost on every switch;
// this module-level registry holds the terminal (the xterm instance, with its scrollback) and the
// stream's resume cursor per session id, outliving the view. A returning view re-attaches the
// terminal's element and reopens the stream from `state.next`. Disposal: eviction past the cap and
// session end (keptTerminals.ts calls `disposeTerminalsExcept`), a changed daemon or orchestrator
// (`acquireTerminal`), and sign-out (`resetTerminals`). It holds no xterm import, so the native
// build, which has no terminal, can share it.
import type { DaemonId, SessionId } from "@micold/protocol";
import { initialStream, type StreamState } from "./stream";

/** What the terminal's surface shows: nothing before the stream opens, nothing while open, or output. */
export type TerminalScreen = "connecting" | "empty" | "output";

export interface KeptTerm {
  readonly daemon: DaemonId;
  /** What the stream belongs to (the orchestrator API): another one means another set of terminals. */
  readonly owner: object;
  /** The stream's state as the view left it: its `next` is where a returning view resumes. */
  state: StreamState;
  screen: TerminalScreen;
  /** The view's own terminal object, opaque here. */
  readonly payload: unknown;
  disposed: boolean;
  dispose(): void;
}

const entries = new Map<SessionId, KeptTerm>();

function drop(session: SessionId, entry: KeptTerm): void {
  if (entries.get(session) === entry) entries.delete(session);
  if (entry.disposed) return;
  entry.disposed = true;
  entry.dispose();
}

/** The kept terminal of `session`, or a new one from `create` when there is none for this daemon and owner. */
export function acquireTerminal(session: SessionId, daemon: DaemonId, owner: object, create: () => { payload: unknown; dispose(): void }): KeptTerm {
  const kept = entries.get(session);
  if (kept && !kept.disposed && kept.daemon === daemon && kept.owner === owner) return kept;
  if (kept) drop(session, kept);
  const made = create();
  const entry: KeptTerm = { daemon, owner, state: initialStream(), screen: "connecting", payload: made.payload, disposed: false, dispose: made.dispose };
  entries.set(session, entry);
  return entry;
}

export function peekTerminal(session: SessionId): KeptTerm | undefined {
  return entries.get(session);
}

export function disposeTerminal(session: SessionId): void {
  const entry = entries.get(session);
  if (entry) drop(session, entry);
}

/** Disposes every kept terminal not in `keep`: the evicted and the ended. */
export function disposeTerminalsExcept(keep: ReadonlySet<SessionId>): void {
  for (const [session, entry] of [...entries]) if (!keep.has(session)) drop(session, entry);
}

/** Sign-out: no terminal outlives the signed-in user. */
export function resetTerminals(): void {
  for (const [session, entry] of [...entries]) drop(session, entry);
}

/** The sessions with a kept terminal (tests). */
export function keptTerminalIds(): SessionId[] {
  return [...entries.keys()];
}
