// #1956 T004 (FR-002, FR-006, SC-004): grouping of a worktree's sessions, over every state.
import { daemonId, locationId, projectId, sessionId, type Session, type SessionState, type Snapshot } from "@micold/protocol";
import { parallelCount, worktreeRuns } from "../../../../src/features/coordination/runs/runs";

const STATES: SessionState[] = ["working", "waiting", "idle", "error", "stopped"];
const loc = locationId("l1");

function snap(sessions: Partial<Session>[], status: "online" | "offline" = "online"): Snapshot {
  return {
    seq: 0,
    daemons: [{ id: daemonId("d"), name: "d", status }],
    projects: [{ id: projectId("p"), daemonId: daemonId("d"), name: "p" }],
    locations: [{ id: loc, projectId: projectId("p"), name: "w", branch: "b", isDefault: false }],
    sessions: sessions.map((s, i) => ({ id: sessionId(`s${i}`), locationId: loc, name: `n${i}`, kind: "structured", state: "idle", ...s }) as Session),
  };
}

describe("worktreeRuns", () => {
  it("puts working and waiting in running, idle, error and stopped in notRunning", () => {
    const r = worktreeRuns(snap(STATES.map((state) => ({ state }))), loc);
    expect(r.running.map((x) => x.session.state).sort()).toEqual(["waiting", "working"]);
    expect(r.notRunning.map((x) => x.session.state).sort()).toEqual(["error", "idle", "stopped"]);
    expect(r.notRunning.find((x) => x.session.state === "error")?.isError).toBe(true);
  });

  it("never counts an offline daemon's or unreachable session as running", () => {
    const offline = worktreeRuns(snap([{ state: "working" }, { state: "working" }], "offline"), loc);
    expect(offline.parallelCount).toBe(0);
    expect(offline.running.every((r) => !r.available)).toBe(true);
    const one = worktreeRuns(snap([{ state: "working" }, { state: "working", reachable: false }]), loc);
    expect(one.parallelCount).toBe(1);
    expect(one.running.map((r) => r.available)).toEqual([true, false]);
  });

  it("counts available running sessions: the badge threshold is 2 (parallelCount)", () => {
    expect(parallelCount(snap([{ state: "working" }, { state: "waiting" }, { state: "idle" }]), loc)).toBe(2);
    expect(parallelCount(snap([{ state: "working" }]), loc)).toBe(1);
  });

  it("orders each group by Overview urgency (a flagged one first, waiting before working), then snapshot order", () => {
    const r = worktreeRuns(snap([{ state: "working" }, { state: "working" }, { state: "waiting" }]), loc);
    expect(r.running.map((x) => x.session.id)).toEqual(["s2", "s0", "s1"]);
    const e = worktreeRuns(snap([{ state: "idle" }, { state: "error" }, { state: "stopped" }]), loc);
    expect(e.notRunning.map((x) => x.session.id)).toEqual(["s1", "s0", "s2"]);
  });

  it("does not rank a finished worker as needing the user (3075)", () => {
    const child = { unit: "u", session: "s0", coordinator: "c", project: "p", workspace: [], state: "done" as const, last_activity: 0, prs: [], ready_to_close: false };
    const r = worktreeRuns({ ...snap([{ state: "waiting" }, { state: "waiting" }]), children: [child] }, loc);
    expect(r.running.map((x) => x.session.id)).toEqual(["s1", "s0"]);
  });

  it("puts every session in exactly one group for every state and reachability (SC-004)", () => {
    for (const state of STATES)
      for (const reachable of [true, false, undefined])
        for (const status of ["online", "offline"] as const) {
          const r = worktreeRuns(snap([{ state, ...(reachable === undefined ? {} : { reachable }) }], status), loc);
          expect(r.running.length + r.notRunning.length).toBe(1);
        }
  });

  it("ignores other worktrees' sessions", () => {
    const s = snap([{ state: "working" }, { state: "working", locationId: locationId("other") }]);
    expect(worktreeRuns(s, loc).running).toHaveLength(1);
  });
});
