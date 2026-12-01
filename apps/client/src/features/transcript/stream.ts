// A structured session's transcript as the view holds it (#2061 T051, contracts/structured-ws.md).
// Pure: the history on open replaces what is held (a new relay numbers from 1 again), live entries
// append in `seq` order with repeats dropped, and a reset asks the view to open again.
import type { ContentEntry, TranscriptEvent } from "@micold/protocol";

export type TranscriptConnection = "opening" | "live" | "disconnected" | "refused" | "closed";

export interface TranscriptState {
  entries: ContentEntry[];
  connection: TranscriptConnection;
  /** The refusal's reason, while `connection` is `refused`. */
  refused: string | null;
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

const bySeq = (a: ContentEntry, b: ContentEntry) => a.seq - b.seq;

/** `entries` with the new ones whose `seq` is not held yet, in `seq` order. */
function merge(held: ContentEntry[], fresh: ContentEntry[]): ContentEntry[] {
  const seen = new Set(held.map((e) => e.seq));
  const added = fresh.filter((e) => !seen.has(e.seq) && (seen.add(e.seq), true));
  return added.length === 0 ? held : [...held, ...added].sort(bySeq);
}

export function onTranscriptEvent(state: TranscriptState, event: TranscriptEvent): TranscriptStep {
  const step = (next: TranscriptState, reopen = false): TranscriptStep => ({ state: next, reopen });
  if (state.connection === "closed") return step(state);
  switch (event.type) {
    case "opened":
      return step({ entries: merge(merge([], event.entries), state.early), connection: "live", refused: null, early: [] });
    case "entries":
      if (state.connection === "opening") return step({ ...state, early: [...state.early, ...event.entries] });
      if (state.connection !== "live") return step(state);
      return step({ ...state, entries: merge(state.entries, event.entries) });
    case "reset":
      return step(initialTranscript(), true);
    case "refused":
      return step({ ...state, connection: "refused", refused: event.reason });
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
