// #2061 T063: hidden terminals are capped, the least recently shown dropped first.
import { daemonId, type SessionId } from "@micold/protocol";
import { showTerminal, type KeptTerminal } from "../../src/features/session/keptTerminals";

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
