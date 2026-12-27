// 2174 T006 (FR-004, data-model *Triage group*): the Overview as a triage board.
import type { DaemonId, LocationId, ProjectId, Session, SessionId, SessionState, Snapshot } from "@micold/protocol";
import { filterTriage, sessionTotal, TRIAGE_ORDER, triage, triageGroup } from "../../../../src/features/platform/overview/triage";

const CONNECTED = { kind: "connected" } as const;
const s = (id: string, state: SessionState, location = "l1", attention?: boolean): Session => ({
  id: id as SessionId,
  locationId: location as LocationId,
  name: id,
  kind: "terminal",
  state,
  ...(attention === undefined ? {} : { attention }),
});

/** Two daemons (d2 may be offline), one project each, worktrees l1-l3 on d1 and l4 on d2. */
function snapshot(sessions: Session[], d2: "online" | "offline" = "online"): Snapshot {
  return {
    seq: 1,
    daemons: [
      { id: "d1" as DaemonId, name: "one", status: "online" },
      { id: "d2" as DaemonId, name: "two", status: d2 },
    ],
    projects: [
      { id: "p1" as ProjectId, daemonId: "d1" as DaemonId, name: "p1" },
      { id: "p2" as ProjectId, daemonId: "d2" as DaemonId, name: "p2" },
    ],
    locations: ["l1", "l2", "l3", "l4"].map((id) => ({ id: id as LocationId, projectId: (id === "l4" ? "p2" : "p1") as ProjectId, name: id, branch: id, isDefault: false })),
    sessions,
  } as Snapshot;
}
const cardsOf = (board: ReturnType<typeof triage>) => board.groups.map((g) => [g.id, g.cards.map((c) => c.row.location.id)]);

describe("triageGroup", () => {
  it("puts waiting or flagged sessions in needs-you, then errors, working, idle (stopped with idle)", () => {
    expect(triageGroup(s("a", "waiting"), undefined)).toBe("needs-you");
    expect(triageGroup(s("a", "working", "l1", true), undefined)).toBe("needs-you");
    expect(triageGroup(s("a", "error"), undefined)).toBe("errors");
    expect(triageGroup(s("a", "working"), undefined)).toBe("working");
    expect(triageGroup(s("a", "idle"), undefined)).toBe("idle");
    expect(triageGroup(s("a", "stopped"), undefined)).toBe("idle");
  });

  it("groups the open waiting session as idle", () => {
    expect(triageGroup(s("a", "waiting"), "a" as SessionId)).toBe("idle");
  });

  it("orders the groups needs-you, errors, working, idle", () => {
    expect(TRIAGE_ORDER).toEqual(["needs-you", "errors", "working", "idle"]);
  });
});

describe("triage of workers (3075)", () => {
  it("counts only the worker that waits for the user", () => {
    const sessions = [s("done", "waiting", "l1", true), s("gone", "stopped", "l2", true), s("asks", "waiting", "l3", true)];
    const child = (session: string, state: "done" | "waiting_on_user") => ({ unit: session, session, coordinator: "c", project: "p", workspace: [], state, last_activity: 0, prs: [], ready_to_close: false });
    const board = triage({ ...snapshot(sessions), children: [child("done", "done"), child("gone", "done"), child("asks", "waiting_on_user")] }, CONNECTED, undefined);
    expect(board.counts["needs-you"]).toBe(1);
    expect(board.counts.idle).toBe(2);
    expect(board.needsYou.map((x) => x.id)).toEqual(["asks"]);
    // A filter lists what its chip counts (3069 FR-004).
    const listed = (group: "needs-you" | "idle") => filterTriage(board, group, undefined).groups.flatMap((g) => g.cards.flatMap((c) => c.sessions.map((r) => r.session.id)));
    expect(listed("needs-you")).toEqual(["asks"]);
    expect(listed("idle")).toEqual(["done", "gone"]);
  });
});

describe("triage", () => {
  it("puts each card in the group of its most urgent session, lines most urgent first, empty groups omitted", () => {
    const board = triage(
      snapshot([s("a", "idle", "l1"), s("b", "error", "l1"), s("c", "working", "l2"), s("d", "stopped", "l3"), s("e", "waiting", "l3")]),
      CONNECTED,
      undefined,
    );
    expect(cardsOf(board)).toEqual([
      ["needs-you", ["l3"]],
      ["errors", ["l1"]],
      ["working", ["l2"]],
    ]);
    expect(board.groups[1]!.cards[0]!.sessions.map((r) => r.session.id)).toEqual(["b", "a"]);
    expect(board.groups[0]!.cards[0]!.sessions.map((r) => r.session.id)).toEqual(["e", "d"]);
  });

  it("counts sessions, not cards, per group", () => {
    const board = triage(snapshot([s("a", "waiting", "l1"), s("b", "waiting", "l1"), s("c", "working", "l1"), s("d", "idle", "l2")]), CONNECTED, undefined);
    expect(board.counts).toEqual({ "needs-you": 2, errors: 0, working: 1, idle: 1 });
    expect(board.needsYou.map((x) => x.id)).toEqual(["a", "b"]);
  });

  it("lists the needs-you sessions in board order: group card order, then line order", () => {
    const board = triage(snapshot([s("a", "idle", "l1", true), s("b", "working", "l2"), s("c", "waiting", "l2")]), CONNECTED, undefined);
    expect(board.needsYou.map((x) => x.id)).toEqual(["a", "c"]);
  });

  it("leaves worktrees with no session off the board", () => {
    const board = triage(snapshot([s("a", "working", "l2")]), CONNECTED, undefined);
    expect(cardsOf(board)).toEqual([["working", ["l2"]]]);
  });

  it("leaves an offline daemon's sessions out of the counts, with an offline note", () => {
    const board = triage(snapshot([s("a", "waiting", "l1"), s("b", "waiting", "l4"), s("c", "error", "l4")], "offline"), CONNECTED, undefined);
    expect(board.counts).toEqual({ "needs-you": 1, errors: 0, working: 0, idle: 0 });
    expect(board.needsYou.map((x) => x.id)).toEqual(["a"]);
    expect(board.offline).toBe(2);
    expect(cardsOf(board)).toEqual([["needs-you", ["l1", "l4"]]]);
    expect(board.groups[0]!.cards[1]!.stale).toBe(true);
  });

  it("is memoised per snapshot, open session and connection", () => {
    const snap = snapshot([s("a", "waiting")]);
    expect(triage(snap, CONNECTED, undefined)).toBe(triage(snap, CONNECTED, undefined));
    expect(triage(snap, CONNECTED, "a" as SessionId)).not.toBe(triage(snap, CONNECTED, undefined));
  });
});

describe("filterTriage (3069 FR-004)", () => {
  const sessions = [s("a", "idle", "l1"), s("b", "error", "l1"), s("c", "working", "l2"), s("d", "error", "l4")];
  const lines = (board: ReturnType<typeof triage>) => board.groups.map((g) => [g.id, g.cards.flatMap((c) => c.sessions.map((r) => r.session.id))]);

  it("leaves every group under All", () => {
    const board = triage(snapshot(sessions), CONNECTED, undefined);
    expect(filterTriage(board, "all", undefined)).toBe(board);
  });

  it("lists the group's sessions alone, one by one, also an offline daemon's which is not counted", () => {
    const board = triage(snapshot(sessions, "offline"), CONNECTED, undefined);
    expect(lines(filterTriage(board, "errors", undefined))).toEqual([["errors", ["b", "d"]]]);
    expect(board.counts.errors).toBe(1);
    expect(sessionTotal(board)).toBe(3);
  });

  it("has no group where none is listed", () => {
    expect(filterTriage(triage(snapshot(sessions), CONNECTED, undefined), "needs-you", undefined).groups).toEqual([]);
  });

  it("is not empty at a count of 0 while an offline daemon's session is listed", () => {
    const board = triage(snapshot([s("d", "error", "l4")], "offline"), CONNECTED, undefined);
    expect(board.counts.errors).toBe(0);
    expect(filterTriage(board, "errors", undefined).groups).toHaveLength(1);
  });
});
