// 2174 T005 (FR-002, SC-001, data-model *Needs-you set*): one meaning of "needs you" for the status
// bar, the Overview's needs-you group and the attention list.
import type { ChildRow, ChildState, Session, SessionId, SessionState, WorkerPodView } from "@micold/protocol";
import { buildFixture } from "@micold/protocol/mock";
import { marked, needsYou, shownState, toNotify, workersOf } from "../../../../src/features/sessions/attention/attention";
import { triage } from "../../../../src/features/platform/overview/triage";

const STATES: SessionState[] = ["working", "waiting", "idle", "error", "stopped"];
const session = (id: string, state: SessionState, attention?: boolean): Session => ({
  id: id as SessionId,
  locationId: "l" as Session["locationId"],
  name: id,
  kind: "structured",
  state,
  ...(attention === undefined ? {} : { attention }),
});
const OPEN = "open" as SessionId;
const row = (session: string, state: ChildState, pod?: WorkerPodView["state"], question?: string): ChildRow => ({
  unit: session,
  session,
  coordinator: "c",
  project: "p",
  workspace: [],
  state,
  last_activity: 0,
  prs: [],
  ready_to_close: false,
  ...(pod ? { pod: { state: pod } as WorkerPodView } : {}),
  ...(question ? { question } : {}),
});

describe("needsYou", () => {
  it.each(STATES)("a %s session needs the user only when waiting or flagged, never when stopped", (state) => {
    expect(needsYou(session("a", state), undefined)).toBe(state === "waiting");
    expect(needsYou(session("a", state, true), undefined)).toBe(state !== "stopped");
    expect(needsYou(session("a", state, false), undefined)).toBe(state === "waiting");
  });

  it("leaves out the session open in view", () => {
    expect(needsYou(session("open", "waiting", true), OPEN)).toBe(false);
  });

  it("defines the attention list: waiting or flagged, open one excluded, snapshot order", () => {
    const sessions = [session("a", "waiting"), session("b", "working"), session("c", "idle", true), session("open", "waiting")];
    expect(sessions.filter((s) => needsYou(s, OPEN)).map((s) => s.id)).toEqual(["a", "c"]);
  });

  it("keeps notifications for flagged sessions only", () => {
    const sessions = [session("a", "waiting"), session("b", "idle", true)];
    expect(toNotify(new Set(), sessions, undefined, false).map((s) => s.id)).toEqual(["b"]);
  });

  it("counts the same sessions as the Overview's needs-you group over every state mix of the mock (SC-001)", () => {
    const base = buildFixture();
    for (let shift = 0; shift < STATES.length; shift += 1) {
      for (const flagEvery of [0, 2, 3]) {
        const sessions = base.sessions.map((s, i) => ({ ...s, state: STATES[(i + shift) % STATES.length]!, attention: flagEvery > 0 && i % flagEvery === 0 }));
        const snapshot = { ...base, sessions };
        const open = sessions[1]!.id;
        // The expected ids come from the rule written out here (waiting or flagged, not stopped, minus the open session), not from needsYou().
        const expected = sessions.filter((s) => s.state !== "stopped" && (s.state === "waiting" || s.attention) && s.id !== open).map((s) => s.id).sort();
        const board = triage(snapshot, { kind: "connected" }, open);
        expect(board.counts["needs-you"]).toBe(expected.length);
        expect(board.needsYou.map((s) => s.id).sort()).toEqual(expected);
      }
    }
  });
});

// 3075: a coordinator's worker needs the user only while it waits for their own answer.
describe("needsYou for workers", () => {
  const needs = (state: SessionState, child: ChildRow) => needsYou(session("w", state, true), undefined, workersOf([child]));

  it("leaves out a finished worker and a stopped one, though flagged", () => {
    expect(needs("waiting", row("w", "working"))).toBe(false);
    expect(needs("waiting", row("w", "done"))).toBe(false);
    expect(needs("stopped", row("w", "stopped"))).toBe(false);
    expect(needs("stopped", row("w", "waiting_on_user"))).toBe(false);
  });

  it("keeps a worker waiting on the user, and one whose pod is kept, stopped or not", () => {
    expect(needs("waiting", row("w", "waiting_on_user"))).toBe(true);
    expect(needs("stopped", row("w", "done", "kept"))).toBe(true);
  });

  it("does not count a worker whose pod is unreachable", () => {
    expect(needs("waiting", row("w", "waiting_on_user", "unreachable"))).toBe(false);
  });

  it("keeps the rule for a coordinator's own session and the user's", () => {
    expect(needsYou(session("own", "waiting"), undefined, workersOf([row("w", "working")]))).toBe(true);
  });

  it("marks a row by the flag, or for a worker by what it waits for", () => {
    expect(marked(session("u", "working", true), undefined)).toBe(true);
    expect(marked(session("u", "stopped", true), undefined)).toBe(false);
    expect(marked(session("w", "waiting", true), row("w", "working"))).toBe(false);
    expect(marked(session("w", "waiting"), row("w", "waiting_on_user"))).toBe(true);
  });

  it("shows a finished worker as idle, and every other session as it is", () => {
    expect(shownState(session("w", "waiting"), row("w", "done"))).toBe("idle");
    expect(shownState(session("w", "waiting"), row("w", "waiting_on_user"))).toBe("waiting");
    expect(shownState(session("w", "waiting"), row("w", "done", "kept"))).toBe("waiting");
    expect(shownState(session("w", "waiting"), row("w", "waiting_on_user", "unreachable"))).toBe("waiting");
    expect(shownState(session("w", "working"), row("w", "working"))).toBe("working");
    expect(shownState(session("u", "waiting"), undefined)).toBe("waiting");
  });

  it("notifies a worker when it starts to wait, not for a finished turn or a pending question", () => {
    const sessions = [session("w", "waiting", true)];
    const notified = (child: ChildRow) => toNotify(new Set(), sessions, undefined, false, workersOf([child])).map((s) => s.id);
    expect(notified(row("w", "working"))).toEqual([]);
    expect(notified(row("w", "waiting_on_user"))).toEqual(["w"]);
    expect(notified(row("w", "done", "kept"))).toEqual(["w"]);
    expect(notified(row("w", "waiting_on_user", undefined, "rq-1"))).toEqual(["w"]);
    const asked = workersOf([row("w", "waiting_on_user", undefined, "rq-1")]);
    expect(toNotify(new Set(), sessions, undefined, false, asked, new Set(["rq-1"]))).toEqual([]);
  });
});
