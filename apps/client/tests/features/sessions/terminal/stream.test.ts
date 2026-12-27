// #2061 T018: the terminal stream's resume, dedupe and state machine (data-model *TerminalStreamState*).
import type { TerminalEvent } from "@micold/protocol";
import { initialStream, noPending, onEvent, PENDING_INPUT_LIMIT, queueInput, reopen, settleInput, takeSerial, type StreamState } from "../../../../src/features/sessions/terminal/stream";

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

describe("input typed while opening (#2232 FR-003)", () => {
  const held = (...parts: string[]) => parts.reduce((p, s) => queueInput(p, bytes(s)), noPending);
  const text = (chunks: readonly Uint8Array[]) => chunks.map((c) => String.fromCharCode(...c));

  it("holds input in order while opening, and says nothing yet", () => {
    const outcome = settleInput(initialStream(), held("a", "bc"));
    expect(outcome.send).toEqual([]);
    expect(text(outcome.pending.chunks)).toEqual(["a", "bc"]);
    expect(outcome.unsent).toBe(false);
  });

  it("sends the held input in order once live, and empties the hold", () => {
    const outcome = settleInput(live(), held("a", "bc"));
    expect(text(outcome.send)).toEqual(["a", "bc"]);
    expect(outcome.pending).toBe(noPending);
    expect(outcome.unsent).toBe(false);
  });

  it("drops input over the 64 KiB cap whole, keeps what fits, and reports it once sent", () => {
    const big = new Uint8Array(PENDING_INPUT_LIMIT - 1);
    const pending = queueInput(queueInput(queueInput(noPending, big), bytes("ab")), bytes("c"));
    expect(pending.bytes).toBe(PENDING_INPUT_LIMIT);
    expect(pending.overflowed).toBe(true);
    const outcome = settleInput(live(), pending);
    expect(outcome.send).toHaveLength(2);
    expect(outcome.unsent).toBe(true);
  });

  it.each(["disconnected", "ended"] as const)("discards held input with the note when the stream is %s", (connection) => {
    const outcome = settleInput({ ...initialStream(), connection }, held("a"));
    expect(outcome.send).toEqual([]);
    expect(outcome.pending).toBe(noPending);
    expect(outcome.unsent).toBe(true);
  });

  it("discards held input with the note when the open was refused", () => {
    const outcome = settleInput(initialStream(), held("a"), true);
    expect(outcome).toMatchObject({ send: [], unsent: true });
  });

  it("has nothing to report when nothing was held", () => {
    expect(settleInput({ ...initialStream(), connection: "ended" }, noPending).unsent).toBe(false);
  });
});
