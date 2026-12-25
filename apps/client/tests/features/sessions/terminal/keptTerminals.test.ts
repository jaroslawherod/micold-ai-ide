// #2061 T063: hidden terminals are capped, the least recently shown dropped first.
import { daemonId, type SessionId } from "@micold/protocol";
import { pruneKeptTerminals, resetKeptTerminals, showTerminal, useKeptTerminals, type KeptTerminal } from "../../../../src/features/sessions/keptTerminals";

const d = daemonId("d1");
const id = (n: number) => `s${n}` as SessionId;
const ids = (kept: KeptTerminal[]) => kept.map((k) => k.id);

describe("showTerminal", () => {
  it("adds a newly shown terminal at the end and keeps one shown again where it is", () => {
    let kept = showTerminal([], id(1), d);
    kept = showTerminal(kept, id(2), d);
    kept = showTerminal(kept, id(1), d);
    expect(ids(kept)).toEqual([id(1), id(2)]);
  });

  it("replaces the daemon of a terminal shown again with another one", () => {
    const d2 = daemonId("d2");
    const kept = showTerminal(showTerminal([], id(1), d), id(1), d2);
    expect(kept.map((k) => k.daemon)).toEqual([d2]);
  });

  it("past the cap drops the least recently shown, not the oldest added", () => {
    let kept: KeptTerminal[] = [];
    for (const n of [1, 2, 3]) kept = showTerminal(kept, id(n), d, undefined, 3);
    kept = showTerminal(kept, id(1), d, undefined, 3);
    kept = showTerminal(kept, id(4), d, undefined, 3);
    expect(ids(kept)).toEqual([id(1), id(3), id(4)]);
  });

  it("never drops the terminal just shown", () => {
    let kept: KeptTerminal[] = [];
    for (let n = 1; n <= 20; n++) kept = showTerminal(kept, id(n), d);
    expect(kept).toHaveLength(8);
    expect(ids(kept)).toContain(id(20));
  });

  it("drops terminals no longer live before applying the cap", () => {
    let kept: KeptTerminal[] = [];
    for (const n of [1, 2, 3]) kept = showTerminal(kept, id(n), d, undefined, 3);
    kept = showTerminal(kept, id(4), d, (s) => s !== id(2), 3);
    expect(ids(kept)).toEqual([id(1), id(3), id(4)]);
  });
});

describe("useKeptTerminals", () => {
  beforeEach(() => resetKeptTerminals());

  it("keeps the list across a view's life, the companion before the shown one", () => {
    const { show } = useKeptTerminals.getState();
    show(id(1), d, () => true, { id: id(2), daemon: d });
    show(id(3), d, () => true);
    expect(ids(useKeptTerminals.getState().kept)).toEqual([id(2), id(1), id(3)]);
  });

  it("prunes sessions that are gone and leaves the list alone when none is", () => {
    const { show, prune } = useKeptTerminals.getState();
    show(id(1), d, () => true);
    show(id(2), d, () => true);
    const before = useKeptTerminals.getState().kept;
    prune(() => true);
    expect(useKeptTerminals.getState().kept).toBe(before);
    prune((s) => s === id(2));
    expect(ids(useKeptTerminals.getState().kept)).toEqual([id(2)]);
  });
});

describe("pruneKeptTerminals", () => {
  beforeEach(() => resetKeptTerminals());

  it("drops ended sessions, and does nothing before a snapshot has loaded", () => {
    const { show } = useKeptTerminals.getState();
    show(id(1), d, () => true);
    show(id(2), d, () => true);
    pruneKeptTerminals(undefined);
    expect(ids(useKeptTerminals.getState().kept)).toEqual([id(1), id(2)]);
    pruneKeptTerminals([{ id: id(2) }]);
    expect(ids(useKeptTerminals.getState().kept)).toEqual([id(2)]);
  });
});
