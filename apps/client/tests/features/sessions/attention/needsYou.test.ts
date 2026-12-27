// 2174 T005 (FR-002, SC-001, data-model *Needs-you set*): one meaning of "needs you" for the status
// bar, the Overview's needs-you group and the attention list.
import type { Session, SessionId, SessionState } from "@micold/protocol";
import { buildFixture } from "@micold/protocol/mock";
import { needsYou, toNotify } from "../../../../src/features/sessions/attention/attention";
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

describe("needsYou", () => {
  it.each(STATES)("a %s session needs the user only when waiting or flagged", (state) => {
    expect(needsYou(session("a", state), undefined)).toBe(state === "waiting");
    expect(needsYou(session("a", state, true), undefined)).toBe(true);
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
        // The expected ids come from the rule written out here (waiting or flagged, minus the open session), not from needsYou().
        const expected = sessions.filter((s) => (s.state === "waiting" || s.attention) && s.id !== open).map((s) => s.id).sort();
        const board = triage(snapshot, { kind: "connected" }, open);
        expect(board.counts["needs-you"]).toBe(expected.length);
        expect(board.needsYou.map((s) => s.id).sort()).toEqual(expected);
      }
    }
  });
});
