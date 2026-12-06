// The terminal sessions kept mounted, hidden, beside the shown one (#2061 US1 scenario 7, T063): at
// most MAX_KEPT_TERMINALS, the least recently shown dropped first, so a long day of switching does
// not keep every terminal's xterm and scrollback alive. The list is a store, not view state (#2198
// FR-005): opening a session pushes a route that mounts the content pane anew, and the list must
// outlive it, with the terminals themselves in terminalRegistry.ts. A dropped session's terminal is
// disposed with it.
import type { DaemonId, SessionId } from "@micold/protocol";
import { create } from "zustand";
import { disposeTerminalsExcept, resetTerminals } from "../terminal/terminalRegistry";

export const MAX_KEPT_TERMINALS = 8;

export interface KeptTerminal {
  id: SessionId;
  daemon: DaemonId;
  /** When it was last shown, as a rising count. */
  shown: number;
}

/**
 * `kept` after showing `id`: those no longer `live` (ended, gone from the list) are dropped, `id` is
 * added (or its `shown` raised and its `daemon` replaced, so the registry sees a moved session), the order of the others unchanged so no mounted terminal moves, and
 * past `cap` the least recently shown are dropped.
 */
export function showTerminal(
  kept: readonly KeptTerminal[],
  id: SessionId,
  daemon: DaemonId,
  live: (id: SessionId) => boolean = () => true,
  cap: number = MAX_KEPT_TERMINALS,
): KeptTerminal[] {
  kept = kept.filter((k) => k.id === id || live(k.id));
  const shown = kept.reduce((n, k) => Math.max(n, k.shown), 0) + 1;
  const next = kept.some((k) => k.id === id) ? kept.map((k) => (k.id === id ? { ...k, daemon, shown } : k)) : [...kept, { id, daemon, shown }];
  if (next.length <= cap) return next;
  const keep = new Set(
    [...next]
      .sort((a, b) => b.shown - a.shown)
      .slice(0, cap)
      .map((k) => k.id),
  );
  return next.filter((k) => keep.has(k.id));
}

interface KeptStore {
  kept: KeptTerminal[];
  /** Shows `id` (and `companion` before it, so `id` stays the most recent), disposing what that drops. */
  show(id: SessionId, daemon: DaemonId, live: (id: SessionId) => boolean, companion?: { id: SessionId; daemon: DaemonId }): void;
  /** Drops the terminals of sessions that are no longer listed. */
  prune(live: (id: SessionId) => boolean): void;
}

function commit(kept: KeptTerminal[]): { kept: KeptTerminal[] } {
  disposeTerminalsExcept(new Set(kept.map((k) => k.id)));
  return { kept };
}

export const useKeptTerminals = create<KeptStore>((set) => ({
  kept: [],
  show: (id, daemon, live, companion) =>
    set((s) => commit(showTerminal(companion ? showTerminal(s.kept, companion.id, companion.daemon, live) : s.kept, id, daemon, live))),
  prune: (live) =>
    set((s) => {
      const kept = s.kept.filter((k) => live(k.id));
      return kept.length === s.kept.length ? s : commit(kept);
    }),
}));

/** Prunes the kept terminals of sessions that ended or went away, from any page (not a snapshot still loading). */
export function pruneKeptTerminals(sessions: readonly { id: SessionId }[] | undefined): void {
  if (!sessions) return;
  const live = new Set(sessions.map((s) => s.id));
  useKeptTerminals.getState().prune((id) => live.has(id));
}

/** Sign-out: forget every kept terminal, and dispose them. */
export function resetKeptTerminals(): void {
  useKeptTerminals.setState({ kept: [] });
  resetTerminals();
}
