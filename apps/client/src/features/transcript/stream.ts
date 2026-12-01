// A structured session's transcript as the view holds it (#2061 T051, contracts/structured-ws.md).
// Pure: the history on open replaces what is held (a new relay numbers from 1 again), live entries
// append in `seq` order with repeats dropped, and a reset asks the view to open again.
import type { ApiErrorCode, ContentEntry, TranscriptEvent } from "@micold/protocol";

export type TranscriptConnection = "opening" | "live" | "disconnected" | "refused" | "closed";

export interface TranscriptState {
  entries: ContentEntry[];
  connection: TranscriptConnection;
  /** The refusal, while `connection` is `refused`. */
  refused: { code: ApiErrorCode; reason?: string } | null;
  /** Live entries that arrived before the history: the relay may push before the open is answered. */
  early: ContentEntry[];
}

export interface TranscriptStep {
  state: TranscriptState;
  /** Send `open_transcript` again. */
  reopen: boolean;
}

export function initialTranscript(): TranscriptState {
  return { entries: [], connection: "opening", refused: null, early: [] };
}

/** At most this many live entries are held while the history is awaited. */
const MAX_EARLY = 1000;

const bySeq = (a: ContentEntry, b: ContentEntry) => a.seq - b.seq;

/** `entries` with the new ones whose `seq` is not held yet, in `seq` order. */
function merge(held: ContentEntry[], fresh: ContentEntry[]): ContentEntry[] {
  const seen = new Set(held.map((e) => e.seq));
  const added = fresh.filter((e) => !seen.has(e.seq) && (seen.add(e.seq), true));
  return added.length === 0 ? held : [...held, ...added].sort(bySeq);
}

/** The history with the early entries that continue it: ones that do not follow on from its last
 * `seq` without a hole are left over from an earlier relay and dropped. */
function withEarly(history: ContentEntry[], early: ContentEntry[]): ContentEntry[] {
  let entries = history;
  for (const e of [...early].sort(bySeq)) {
    const last = entries.at(-1)?.seq ?? 0;
    if (e.seq <= last + 1) entries = merge(entries, [e]);
  }
  return entries;
}

export function onTranscriptEvent(state: TranscriptState, event: TranscriptEvent): TranscriptStep {
  const step = (next: TranscriptState, reopen = false): TranscriptStep => ({ state: next, reopen });
  if (state.connection === "closed") return step(state);
  switch (event.type) {
    case "opened":
      return step({ entries: withEarly(merge([], event.entries), state.early), connection: "live", refused: null, early: [] });
    case "entries":
      // Past the cap the oldest are kept: they are the ones that continue the history.
      if (state.connection === "opening") return step({ ...state, early: [...state.early, ...event.entries].slice(0, MAX_EARLY) });
      if (state.connection !== "live") return step(state);
      return step({ ...state, entries: merge(state.entries, event.entries) });
    case "reset":
      return step(initialTranscript(), true);
    case "refused":
      return step({ ...state, connection: "refused", refused: event.reason === undefined ? { code: event.code } : { code: event.code, reason: event.reason }, early: [] });
    case "closed":
      return step({ ...state, connection: "closed" });
    case "disconnected":
      return step({ ...state, connection: "disconnected" });
  }
}

/** Open again after a loss; the entries stay shown until the history replaces them. */
export function reopenTranscript(state: TranscriptState): TranscriptState {
  return { ...state, connection: "opening", refused: null, early: [] };
}
