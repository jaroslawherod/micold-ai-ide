// 2310 T003 (data-model.md): which worktrees a session can go to: live (daemon online and fresh),
// usable (not missing or prunable), and how many sessions each holds.
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, type ConnectionState, type Location, type Snapshot } from "@micold/protocol";
import { isUsable, worktreeChoices } from "../../src/features/session/worktreeChoices";

const connected: ConnectionState = { kind: "connected" };
async function snap(): Promise<Snapshot> {
  return createMockApi().api.orchestrator.getSnapshot();
}
const at = (s: Snapshot, id: string) => worktreeChoices(s, connected).find((c) => c.location.id === id)!;

describe("worktreeChoices", () => {
  it("lists every location whose project is known, with its daemon", async () => {
    const s = await snap();
    const all = worktreeChoices(s, connected);
    expect(all).toHaveLength(s.locations.length);
    expect(at(s, "d1-p2-l3").project.id).toBe("d1-p2");
    expect(at(s, "d1-p2-l3").daemonId).toBe("d1");
  });

  it("skips a location whose project is not listed", async () => {
    const s = await snap();
    const orphan: Location = { ...s.locations[0]!, id: "x-l" as Location["id"], projectId: "nope" as Location["projectId"] };
    expect(worktreeChoices({ ...s, locations: [...s.locations, orphan] }, connected)).toHaveLength(s.locations.length);
  });

  it("is live on an online daemon, and not on an offline or needs-update one", async () => {
    const s = await snap();
    expect(at(s, "d1-p2-l3").live).toBe(true);
    const offline = { ...s, daemons: s.daemons.map((d) => (d.id === daemonId("d1") ? { ...d, status: "offline" as const } : d)) };
    expect(at(offline, "d1-p2-l3").live).toBe(false);
    expect(at(offline, "d2-p1-l4").live).toBe(true);
    const old = { ...s, daemons: s.daemons.map((d) => (d.id === daemonId("d1") ? { ...d, status: "needs-update" as const } : d)) };
    expect(at(old, "d1-p2-l3").live).toBe(false);
  });

  it("is not live while the orchestrator connection is down (stale)", async () => {
    const s = await snap();
    const down: ConnectionState = { kind: "reconnecting" } as ConnectionState;
    expect(worktreeChoices(s, down).some((c) => c.live)).toBe(false);
  });

  it("counts the sessions of each worktree", async () => {
    const s = await snap();
    const withSessions = s.locations.find((l) => s.sessions.some((x) => x.locationId === l.id))!;
    expect(at(s, withSessions.id).sessions).toBe(s.sessions.filter((x) => x.locationId === withSessions.id).length);
    expect(at({ ...s, sessions: [] }, withSessions.id).sessions).toBe(0);
  });

  it("marks a worktree usable unless it is missing or prunable; a locked one is usable", async () => {
    const s = await snap();
    const withStatus = (status: Location["status"]) => ({ ...s, locations: s.locations.map((l) => (l.id === "d1-p2-l3" ? { ...l, status } : l)) });
    expect(at(withStatus(undefined), "d1-p2-l3").usable).toBe(true);
    expect(at(withStatus("locked"), "d1-p2-l3").usable).toBe(true);
    expect(at(withStatus("missing"), "d1-p2-l3").usable).toBe(false);
    expect(at(withStatus("prunable"), "d1-p2-l3").usable).toBe(false);
    expect([isUsable({}), isUsable({ status: "locked" }), isUsable({ status: "missing" })]).toEqual([true, true, false]);
  });
});
