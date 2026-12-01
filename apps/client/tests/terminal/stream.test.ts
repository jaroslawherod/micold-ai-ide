// #2061 T018: the terminal stream's resume, dedupe and state machine (data-model *TerminalStreamState*).
import type { TerminalEvent } from "@micold/protocol";
import { initialStream, onEvent, reopen, takeSerial, type StreamState } from "../../src/features/terminal/stream";

// ASCII only: jsdom has no TextEncoder.
const bytes = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0));
const out = (pos: number, s: string, epoch = 3): TerminalEvent => ({ type: "output", epoch, pos, data: bytes(s) });

function live(pos = 0, epoch = 3): StreamState {
  return onEvent(initialStream(), { type: "opened", epoch, start: 0, pos }).state;
}

describe("terminal stream", () => {
  it("starts opening and goes live on opened, at the opened position", () => {
    expect(initialStream().connection).toBe("opening");
    const state = live(1200);
    expect(state).toMatchObject({ connection: "live", epoch: 3, next: 1200 });
  });

  it("writes contiguous output and advances next", () => {
    const step = onEvent(live(0), out(0, "hello"));
    expect(step.actions).toEqual([{ type: "write", data: bytes("hello") }]);
    expect(step.state.next).toBe(5);
  });

  it("trims an overlapping chunk to the unseen part and drops a fully seen one", () => {
    const after = onEvent(live(0), out(0, "hello")).state;
    expect(onEvent(after, out(3, "lo world")).actions).toEqual([{ type: "write", data: bytes(" world") }]);
    expect(onEvent(after, out(0, "hel")).actions).toEqual([]);
  });

  it("shows a gap marker and continues at its end", () => {
    const step = onEvent(live(1200), { type: "gap", epoch: 3, from: 1200, to: 5000 });
    expect(step.actions).toEqual([{ type: "gap", from: 1200, to: 5000 }]);
    expect(step.state.next).toBe(5000);
    expect(onEvent(step.state, out(5000, "x")).actions).toEqual([{ type: "write", data: bytes("x") }]);
  });

  it("marks the skipped range once when a resume starts past what is retained", () => {
    const lost = onEvent(onEvent(live(0), out(0, "abc")).state, { type: "disconnected" }).state;
    const opened = onEvent(reopen(lost).state, { type: "opened", epoch: 3, start: 5000, pos: 5000 });
    expect(opened.actions).toEqual([{ type: "gap", from: 3, to: 5000 }]);
    expect(onEvent(opened.state, { type: "gap", epoch: 3, from: 3, to: 5000 }).actions).toEqual([]);
  });

  it("clears on reset and continues from the new epoch's position", () => {
    const step = onEvent(onEvent(live(0), out(0, "old")).state, { type: "reset", epoch: 4, pos: 0 });
    expect(step.actions).toEqual([{ type: "clear" }]);
    expect(step.state).toMatchObject({ epoch: 4, next: 0, connection: "live" });
  });

  it("reopens from next when output skips ahead without a gap", () => {
    const step = onEvent(live(10), out(20, "late"));
    expect(step.actions).toEqual([{ type: "reopen", from: { epoch: 3, pos: 10 } }]);
    expect(step.state.connection).toBe("opening");
  });

  it("accepts input only while live, with a monotonic serial", () => {
    expect(takeSerial(initialStream())).toBeNull();
    const first = takeSerial(live())!;
    const second = takeSerial(first.state)!;
    expect([first.serial, second.serial]).toEqual([1, 2]);
    const lost = onEvent(second.state, { type: "disconnected" }).state;
    expect(lost.connection).toBe("disconnected");
    expect(takeSerial(lost)).toBeNull();
    const back = onEvent(reopen(lost).state, { type: "opened", epoch: 3, start: 0, pos: 0 }).state;
    expect(takeSerial(back)!.serial).toBe(3);
  });

  it("reconnects with from = next, or from the start when nothing was seen", () => {
    const seen = onEvent(onEvent(live(0), out(0, "abc")).state, { type: "disconnected" }).state;
    expect(reopen(seen)).toMatchObject({ from: { epoch: 3, pos: 3 }, state: { connection: "opening" } });
    expect(reopen(initialStream()).from).toBeUndefined();
  });

  it("ends for good on ended, keeping the exit status, and ignores later events", () => {
    const ended = onEvent(live(), { type: "ended", exitStatus: 2 }).state;
    expect(ended).toMatchObject({ connection: "ended", exitStatus: 2 });
    expect(takeSerial(ended)).toBeNull();
    expect(onEvent(ended, { type: "disconnected" }).state.connection).toBe("ended");
    expect(onEvent(ended, out(0, "x")).actions).toEqual([]);
  });

  it("ignores output of another epoch than the current one", () => {
    expect(onEvent(live(0, 3), out(0, "x", 2)).actions).toEqual([]);
  });
});
