// A terminal stream's resume, dedupe and state machine (#2061 data-model *TerminalStreamState*). Pure:
// it turns the events of one open stream into what the view does (write, clear, mark a gap, reopen).
import type { TerminalEvent, TerminalPosition } from "@micold/protocol";

export type StreamConnection = "opening" | "live" | "disconnected" | "ended";

export interface StreamState {
  /** The epoch of the output seen so far; null before the first `opened`. */
  epoch: number | null;
  /** The next unseen position. */
  next: number;
  connection: StreamConnection;
  /** The last input serial sent; monotonic for the stream's life. */
  serial: number;
  exitStatus: number | null;
}

export type StreamAction =
  | { type: "write"; data: Uint8Array }
  | { type: "clear" }
  | { type: "gap"; from: number; to: number }
  | { type: "reopen"; from: TerminalPosition };

export interface Step {
  state: StreamState;
  actions: StreamAction[];
}

export function initialStream(): StreamState {
  return { epoch: null, next: 0, connection: "opening", serial: 0, exitStatus: null };
}

const none = (state: StreamState): Step => ({ state, actions: [] });

export function onEvent(state: StreamState, event: TerminalEvent): Step {
  if (state.connection === "ended") return none(state);
  switch (event.type) {
    case "opened": {
      const live = { ...state, epoch: event.epoch, next: event.pos, connection: "live" as const };
      // Resuming past what is still retained: the daemon starts at its oldest byte, so mark the skip
      // here (its `terminal_gap` that follows is then already covered).
      if (event.epoch === state.epoch && event.pos > state.next) return { state: live, actions: [{ type: "gap", from: state.next, to: event.pos }] };
      return none(live);
    }
    case "output": {
      if (state.connection !== "live" || event.epoch !== state.epoch) return none(state);
      if (event.pos > state.next) {
        // Output skipped ahead with no gap message: a protocol error, resume from what we have.
        return { state: { ...state, connection: "opening" }, actions: [{ type: "reopen", from: { epoch: event.epoch, pos: state.next } }] };
      }
      const end = event.pos + event.data.length;
      if (end <= state.next) return none(state);
      return { state: { ...state, next: end }, actions: [{ type: "write", data: event.data.subarray(state.next - event.pos) }] };
    }
    case "gap":
      if (event.epoch !== state.epoch || event.to <= state.next) return none(state);
      return { state: { ...state, next: event.to }, actions: [{ type: "gap", from: event.from, to: event.to }] };
    case "reset":
      return { state: { ...state, epoch: event.epoch, next: event.pos, connection: "live" }, actions: [{ type: "clear" }] };
    case "ended":
      return none({ ...state, connection: "ended", exitStatus: event.exitStatus });
    case "disconnected":
      return none({ ...state, connection: "disconnected" });
    case "refused":
      return none(state);
  }
}

/** The next input serial, or null when input is refused (not live: FR-007, FR-009). */
export function takeSerial(state: StreamState): { state: StreamState; serial: number } | null {
  if (state.connection !== "live") return null;
  const serial = state.serial + 1;
  return { state: { ...state, serial }, serial };
}

/** Open again after a loss: from `next` of the epoch seen, or from the start if none was. */
export function reopen(state: StreamState): { state: StreamState; from?: TerminalPosition } {
  const opening = { ...state, connection: "opening" as const };
  return state.epoch === null ? { state: opening } : { state: opening, from: { epoch: state.epoch, pos: state.next } };
}

/** Input typed while the stream is `opening`, held until it opens (#2232 FR-003). */
export interface PendingInput {
  chunks: readonly Uint8Array[];
  bytes: number;
  /** Some input was over the cap and dropped. */
  overflowed: boolean;
}

/** The most input held while a terminal opens: 64 KiB, as much as is ever typed or pasted at once. */
export const PENDING_INPUT_LIMIT = 64 * 1024;

export const noPending: PendingInput = { chunks: [], bytes: 0, overflowed: false };

/** Holds `data` after what is held; over the cap it is dropped whole and `overflowed` says so. */
export function queueInput(pending: PendingInput, data: Uint8Array): PendingInput {
  if (pending.bytes + data.length > PENDING_INPUT_LIMIT) return { ...pending, overflowed: true };
  return { chunks: [...pending.chunks, data], bytes: pending.bytes + data.length, overflowed: pending.overflowed };
}

/**
 * What to do with held input once the stream's state is known: `live` sends it in order, a stream
 * that is `disconnected` or `ended` (or `failed`: the open was refused) discards it, `opening` keeps
 * waiting. `unsent` is true when any input was dropped, so the view says so (never silent: SC-002).
 */
export function settleInput(state: StreamState, pending: PendingInput, failed = false): { send: readonly Uint8Array[]; pending: PendingInput; unsent: boolean } {
  if (state.connection === "live") return { send: pending.chunks, pending: noPending, unsent: pending.overflowed };
  if (failed || state.connection === "disconnected" || state.connection === "ended") return { send: [], pending: noPending, unsent: pending.chunks.length > 0 || pending.overflowed };
  return { send: [], pending, unsent: false };
}
