// The terminal sessions kept mounted, hidden, beside the shown one (#2061 US1 scenario 7, T063): at
// most MAX_KEPT_TERMINALS, the least recently shown dropped first, so a long day of switching does
// not keep every terminal's xterm and scrollback alive.
import type { DaemonId, SessionId } from "@micold/protocol";

export const MAX_KEPT_TERMINALS = 8;

export interface KeptTerminal {
  id: SessionId;
  daemon: DaemonId;
  /** When it was last shown, as a rising count. */
  shown: number;
}

/**
 * `kept` after showing `id`: those no longer `live` (ended, gone from the list) are dropped, `id` is
 * added (or its `shown` raised), the order of the others unchanged so no mounted terminal moves, and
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
  const next = kept.some((k) => k.id === id) ? kept.map((k) => (k.id === id ? { ...k, shown } : k)) : [...kept, { id, daemon, shown }];
  if (next.length <= cap) return next;
  const keep = new Set(
    [...next]
      .sort((a, b) => b.shown - a.shown)
      .slice(0, cap)
      .map((k) => k.id),
  );
  return next.filter((k) => keep.has(k.id));
}
