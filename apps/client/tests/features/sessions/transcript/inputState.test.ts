// #3001 T012: the session's turn, hold and queue as the view holds them (data-model.md, *In the
// client*). `null` is unknown; a push of another open is never applied.
import type { SessionInputView } from "@micold/protocol";
import { initialTranscript, NO_INPUT, onTranscriptEvent, reopenTranscript, type TranscriptState } from "../../../../src/features/sessions/transcript/stream";

const input = (turn: number): SessionInputView => ({ turn: { phase: "busy", turn, stop: "none" }, hold: false, queue: [] });
const opened = (state: TranscriptState, stream: number, view?: SessionInputView) => onTranscriptEvent(state, { type: "opened", entries: [], stream, ...(view ? { input: view } : {}) }).state;
const push = (state: TranscriptState, stream: number, view: SessionInputView) => onTranscriptEvent(state, { type: "input", stream, input: view }).state;

describe("transcript input state", () => {
  it("is unknown before the first open, then what the open says", () => {
    expect(initialTranscript().input).toBeNull();
    const s = opened(initialTranscript(), 1, input(5));
    expect(s.input).toEqual(input(5));
    expect(s.stream).toBe(1);
  });

  it("an open without an input is an agent that does not run and an empty queue", () => {
    expect(opened(initialTranscript(), 1).input).toEqual({ turn: { phase: "not_running" }, hold: false, queue: [] });
    expect(NO_INPUT.queue).toEqual([]);
  });

  it("a push of the open's number replaces it, one of another number is dropped", () => {
    const s = push(opened(initialTranscript(), 2, input(5)), 2, input(6));
    expect(s.input).toEqual(input(6));
    expect(push(s, 1, input(3))).toBe(s);
  });

  it("a push before its open is applied after it, an older open's is dropped", () => {
    let s = push(initialTranscript(), 1, input(3));
    s = push(s, 2, input(6));
    s = push(s, 2, input(7));
    s = push(s, 1, input(4));
    expect(s.input).toBeNull();
    s = opened(s, 2, input(5));
    expect(s.input).toEqual(input(7));
    expect(s.earlyInputs).toEqual([]);
    expect(opened(push(initialTranscript(), 1, input(3)), 2, input(5)).input).toEqual(input(5));
  });

  it("a reset makes it unknown", () => {
    expect(onTranscriptEvent(opened(initialTranscript(), 1, input(5)), { type: "reset" }).state.input).toBeNull();
  });

  it("a lost connection and a reconnect keep the last one until the next open", () => {
    let s = onTranscriptEvent(opened(initialTranscript(), 1, input(5)), { type: "disconnected" }).state;
    expect(push(s, 1, input(6))).toBe(s);
    s = reopenTranscript(s);
    expect(s.input).toEqual(input(5));
    // The open is not answered yet: nothing of the last one's number is applied.
    s = push(s, 1, input(6));
    expect(s.input).toEqual(input(5));
    s = opened(s, 3);
    expect(s.input).toEqual(NO_INPUT);
  });
});
