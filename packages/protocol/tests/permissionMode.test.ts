// #2206 T014 (FR-001, FR-003): the client API's permission mode, in the mock and in the real client.
import { createMockApi } from "../src/mock";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { ApiError } from "../src/api";
import { daemonId, locationId, projectId, sessionId } from "../src/types";
import { FakeClock, FakeTransport } from "./fakes";

const d1 = daemonId("d1");
const where = { daemon: d1, project: projectId("p1"), location: locationId("l1") };
const s9 = sessionId("s9");

async function connected(session?: Record<string, unknown>) {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  const snapshot = { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: session ? [session] : [] };
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot });
  await snap;
  const lastId = () => transport.sent.at(-1)!.id as number;
  return { transport, api, lastId, snap: await snap };
}

describe("RealOrchestratorApi permission mode (#2206)", () => {
  it("sends the chosen mode on create, and none when none was chosen", async () => {
    const { api, transport, lastId } = await connected();
    const created = api.createSession(where, { provider: "claude_code" }, { structured: true, permissionMode: "plan" });
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_session", structured: true, permission_mode: "plan" });
    transport.deliver({ id: lastId(), type: "session_created", session: "s9" });
    await expect(created).resolves.toBe("s9");
    const plain = api.createSession(where, { provider: "claude_code" }, { structured: true });
    expect(transport.sent.at(-1)).not.toHaveProperty("permission_mode");
    transport.deliver({ id: lastId(), type: "session_created", session: "s10" });
    await plain;
  });

  it("sets the mode, resolving on ok and rejecting on a refusal", async () => {
    const { api, transport, lastId } = await connected();
    const set = api.setPermissionMode({ daemon: d1, session: s9 }, "auto");
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_permission_mode", daemon: "d1", session: "s9", mode: "auto" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(set).resolves.toBeUndefined();
    const refused = api.setPermissionMode({ daemon: d1, session: s9 }, "auto");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "daemon_needs_upgrade", message: "old" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "daemon_needs_upgrade"));
  });

  it("exposes a row's mode and its Auto fallback", async () => {
    const row = { id: "s9", location_id: "l1", name: "claude", kind: "structured", permission_mode: "auto", auto_unavailable: true, state: "idle", reachable: true };
    const { snap } = await connected(row);
    expect(snap.sessions[0]).toMatchObject({ permissionMode: "auto", autoUnavailable: true });
    const plain = await connected({ ...row, permission_mode: "default", auto_unavailable: undefined });
    expect(plain.snap.sessions[0]).toMatchObject({ permissionMode: "default" });
    expect(plain.snap.sessions[0]).not.toHaveProperty("autoUnavailable");
  });
});

describe("mock orchestrator permission mode (#2206)", () => {
  it("creates in the chosen mode and switches it, the feed upserting the row", async () => {
    const { api } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    const loc = snap.locations[0]!;
    const project = snap.projects.find((p) => p.id === loc.projectId)!;
    const at = { daemon: project.daemonId, project: project.id, location: loc.id };
    const id = await api.orchestrator.createSession(at, { provider: "claude_code" }, { structured: true, permissionMode: "auto" });
    let row = (await api.orchestrator.getSnapshot()).sessions.find((s) => s.id === id)!;
    expect(row.permissionMode).toBe("auto");
    await api.orchestrator.setPermissionMode({ daemon: project.daemonId, session: id }, "plan");
    row = (await api.orchestrator.getSnapshot()).sessions.find((s) => s.id === id)!;
    expect(row.permissionMode).toBe("plan");
  });
});
