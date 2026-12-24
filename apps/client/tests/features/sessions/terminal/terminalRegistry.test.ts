// #2198 FR-005: the registry keeps a terminal per session across a view's life, and disposes it on
// eviction, session end, a changed daemon or orchestrator, and sign-out.
import { daemonId, type SessionId } from "@micold/protocol";
import { MAX_KEPT_TERMINALS, resetKeptTerminals, useKeptTerminals } from "../../../../src/features/sessions/keptTerminals";
import { acquireTerminal, disposeTerminal, keptTerminalIds, peekTerminal } from "../../../../src/features/sessions/terminal/terminalRegistry";

const d1 = daemonId("d1");
const id = (n: number) => `s${n}` as SessionId;
const owner = {};

function made() {
  const dispose = jest.fn();
  return { create: () => ({ payload: { n: 1 }, dispose }), dispose };
}

beforeEach(() => resetKeptTerminals());

describe("terminalRegistry", () => {
  it("gives a returning view the same terminal and the cursor it left", () => {
    const { create, dispose } = made();
    const first = acquireTerminal(id(1), d1, owner, create);
    first.state = { ...first.state, epoch: 1, next: 42, connection: "disconnected" };
    first.screen = "output";
    const again = acquireTerminal(id(1), d1, owner, () => {
      throw new Error("a kept terminal is not made again");
    });
    expect(again).toBe(first);
    expect(again.state.next).toBe(42);
    expect(again.screen).toBe("output");
    expect(dispose).not.toHaveBeenCalled();
  });

  it("disposes the old terminal and starts a new one when the daemon changes", () => {
    const a = made();
    const b = made();
    acquireTerminal(id(1), d1, owner, a.create);
    const next = acquireTerminal(id(1), daemonId("d2"), owner, b.create);
    expect(a.dispose).toHaveBeenCalledTimes(1);
    expect(next.state.next).toBe(0);
    expect(peekTerminal(id(1))).toBe(next);
  });

  it("starts anew for another orchestrator", () => {
    const a = made();
    acquireTerminal(id(1), d1, owner, a.create);
    acquireTerminal(id(1), d1, {}, made().create);
    expect(a.dispose).toHaveBeenCalledTimes(1);
  });

  it("disposes once, and forgets the session", () => {
    const a = made();
    acquireTerminal(id(1), d1, owner, a.create);
    disposeTerminal(id(1));
    disposeTerminal(id(1));
    expect(a.dispose).toHaveBeenCalledTimes(1);
    expect(keptTerminalIds()).toEqual([]);
  });

  it("disposes the least recently shown terminal when a ninth is shown (cap 8)", () => {
    const parts = new Map<number, ReturnType<typeof made>>();
    for (let n = 1; n <= MAX_KEPT_TERMINALS; n += 1) {
      parts.set(n, made());
      acquireTerminal(id(n), d1, owner, parts.get(n)!.create);
      useKeptTerminals.getState().show(id(n), d1, () => true);
    }
    useKeptTerminals.getState().show(id(1), d1, () => true);
    parts.set(9, made());
    acquireTerminal(id(9), d1, owner, parts.get(9)!.create);
    useKeptTerminals.getState().show(id(9), d1, () => true);
    expect(parts.get(2)!.dispose).toHaveBeenCalledTimes(1);
    expect(parts.get(1)!.dispose).not.toHaveBeenCalled();
    expect(keptTerminalIds()).not.toContain(id(2));
    expect(keptTerminalIds()).toHaveLength(MAX_KEPT_TERMINALS);
  });

  it("disposes the terminal of a session that is no longer listed", () => {
    const a = made();
    const b = made();
    useKeptTerminals.getState().show(id(1), d1, () => true);
    useKeptTerminals.getState().show(id(2), d1, () => true);
    acquireTerminal(id(1), d1, owner, a.create);
    acquireTerminal(id(2), d1, owner, b.create);
    useKeptTerminals.getState().prune((s) => s !== id(1));
    expect(a.dispose).toHaveBeenCalledTimes(1);
    expect(b.dispose).not.toHaveBeenCalled();
    expect(useKeptTerminals.getState().kept.map((k) => k.id)).toEqual([id(2)]);
  });

  it("disposes every terminal at sign-out", () => {
    const a = made();
    const b = made();
    acquireTerminal(id(1), d1, owner, a.create);
    acquireTerminal(id(2), d1, owner, b.create);
    useKeptTerminals.getState().show(id(1), d1, () => true);
    resetKeptTerminals();
    expect(a.dispose).toHaveBeenCalledTimes(1);
    expect(b.dispose).toHaveBeenCalledTimes(1);
    expect(keptTerminalIds()).toEqual([]);
    expect(useKeptTerminals.getState().kept).toEqual([]);
  });
});
