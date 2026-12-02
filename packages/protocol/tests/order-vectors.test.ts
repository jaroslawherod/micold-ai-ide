// FR-012 parity: the orchestrator's computed order (crates/micold-core/tests/client_api_vectors.rs)
// and this package's reducer agree on every shared vector.
import { applyChanges, changeFromWire, rowKeys, snapshotFromWire } from "../src";
import vectors from "./vectors/sidebar-order.json";
import type { Change as WireChange, DaemonStatus as WireDaemonStatus, SessionState, Snapshot as WireSnapshot } from "../src/generated/client-api";

interface Vector {
  name: string;
  snapshot: WireSnapshot;
  changes: WireChange[];
  expected_keys: string[];
  expected_sessions: Record<string, { state: SessionState; reachable: boolean }>;
  expected_daemons: Record<string, WireDaemonStatus>;
}

const { cases } = vectors as unknown as { cases: Vector[] };

describe("sidebar-order vectors", () => {
  it("has the grouping, offline and remove-then-upsert cases", () => {
    expect(cases.map((c) => c.name)).toEqual(
      expect.arrayContaining(["grouping and nesting with new rows", "a daemon goes offline", "remove then upsert one key"]),
    );
  });

  it.each(cases.map((c) => [c.name, c] as const))("%s: same order and states as the orchestrator", (_name, c) => {
    const after = applyChanges(snapshotFromWire(c.snapshot), c.changes.map(changeFromWire));
    expect(rowKeys(after)).toEqual(c.expected_keys);
    const sessions = Object.fromEntries(after.sessions.map((s) => [s.id, { state: s.state, reachable: s.reachable }]));
    expect(sessions).toEqual(c.expected_sessions);
    const daemons = Object.fromEntries(after.daemons.map((d) => [d.id, d.status]));
    const expected = Object.fromEntries(
      Object.entries(c.expected_daemons).map(([id, s]) => [id, s === "needs_update" ? "needs-update" : s]),
    );
    expect(daemons).toEqual(expected);
  });

  it("applying the same changes one at a time gives the same order", () => {
    for (const c of cases) {
      const after = c.changes
        .map(changeFromWire)
        .reduce((snap, change) => applyChanges(snap, [change]), snapshotFromWire(c.snapshot));
      expect(rowKeys(after)).toEqual(c.expected_keys);
    }
  });
});

// #2061 T058, T059: a row's attention flag and subagent runs, absent when the wire has none.
describe("session rows from the wire", () => {
  const row = { id: "s1", location_id: "l1", name: "s", kind: "structured" as const, state: "waiting" as const, reachable: true };
  const one = (extra: object) => snapshotFromWire({ seq: 1, epoch: 1, daemons: [], projects: [], locations: [], sessions: [{ ...row, ...extra }] }).sessions[0];
  it("carries attention and agents", () => {
    const s = one({ attention: true, agents: [{ id: "a1", agent_type: "Explore", running: true }, { id: "a2", running: false }] });
    expect(s?.attention).toBe(true);
    expect(s?.agents).toEqual([{ id: "a1", agentType: "Explore", running: true }, { id: "a2", running: false }]);
  });
  it("leaves them out when the wire has none", () => {
    const s = one({});
    expect(s).not.toHaveProperty("attention");
    expect(s).not.toHaveProperty("agents");
  });
});

// #2081: a project row's clone, absent once ready or when the wire has none.
describe("project rows from the wire", () => {
  const one = (extra: object) => snapshotFromWire({ seq: 1, epoch: 1, daemons: [], projects: [{ id: "d1:p7", daemon_id: "d1", name: "r", ...extra }], locations: [], sessions: [] }).projects[0];
  it("carries a failed clone", () => {
    const clone = { state: "failed" as const, repo: "o/r", reason: "not_found_or_no_access" as const };
    expect(one({ clone })?.clone).toEqual(clone);
  });
  it("leaves it out when absent or null", () => {
    expect(one({})).not.toHaveProperty("clone");
    expect(one({ clone: null })).not.toHaveProperty("clone");
  });
});
