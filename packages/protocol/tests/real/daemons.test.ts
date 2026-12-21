// #2061 M5g3a: daemon connections on the real client, over a fake socket.
import { ApiError } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const d1 = daemonId("d1");

describe("RealOrchestratorApi daemon connections (#2061 M5g3a)", () => {
  it("lists the daemons' details, a never-seen one without a last seen", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listDaemonDetails();
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_daemon_details" });
    transport.deliver({
      id: lastId(),
      type: "daemon_details",
      rows: [
        { id: "d1", name: "box", status: "needs_update", kind: "kubernetes", protocol_version: 97, last_seen: 1700000000, capabilities: ["x"] },
        { id: "d2", name: "new", status: "offline", kind: "kubernetes", protocol_version: 97, last_seen: 0, capabilities: [] },
      ],
    });
    await expect(rows).resolves.toEqual([
      { id: "d1", name: "box", status: "needs-update", kind: "kubernetes", protocolVersion: 97, lastSeen: 1700000000, capabilities: ["x"] },
      { id: "d2", name: "new", status: "offline", kind: "kubernetes", protocolVersion: 97, capabilities: [] },
    ]);
  });

  it("forgets a daemon and passes the refusal's reason through", async () => {
    const { api, transport, lastId } = await connected();
    const forgotten = api.forgetDaemon(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "forget_daemon", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(forgotten).resolves.toBeUndefined();
    const refused = api.forgetDaemon(d1);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "daemon_online", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "daemon_online"));
  });

  it("reconnects a daemon", async () => {
    const { api, transport, lastId } = await connected();
    const done = api.reconnectDaemon(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "reconnect_daemon", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(done).resolves.toBeUndefined();
  });
});

describe("RealOrchestratorApi environment notice and daemon-wide allowlist (#2175)", () => {
  it("carries a daemon's upgrade notice in its details, names only, and dismisses it", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listDaemonDetails();
    transport.deliver({
      id: lastId(),
      type: "daemon_details",
      rows: [{ id: "d1", name: "box", status: "online", kind: "kubernetes", protocol_version: 106, last_seen: 1, capabilities: [], env_notice: ["AWS_SECRET"] }],
    });
    await expect(rows).resolves.toMatchObject([{ id: "d1", envNotice: ["AWS_SECRET"] }]);
    const done = api.dismissEnvNotice(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "dismiss_env_notice", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(done).resolves.toBeUndefined();
  });

  it("carries a daemon's memory state in its details, and none when it reported none (#2383 FR-013, FR-014)", async () => {
    const { api, transport, lastId } = await connected();
    const memory = { available_mib: 10, current_mib: 5000, events: { high: 0, max: 0, oom: 0, oom_kill: 0 }, limit_mib: 6144, percent_used: 86, reclaimable_mib: 0, taken_at: 1 };
    const rows = api.listDaemonDetails();
    transport.deliver({
      id: lastId(),
      type: "daemon_details",
      rows: [
        { id: "d1", name: "box", status: "online", kind: "kubernetes", protocol_version: 106, last_seen: 1, capabilities: [], memory },
        { id: "d2", name: "mac", status: "online", kind: "kubernetes", protocol_version: 106, last_seen: 1, capabilities: [], memory: null },
      ],
    });
    const [a, b] = await rows;
    expect(a?.memory).toEqual(memory);
    expect(b).not.toHaveProperty("memory");
  });

  it("carries a daemon's Claude state in its details, none when it never reported, and refreshes it (#1952 FR-007, FR-011)", async () => {
    const { api, transport, lastId } = await connected();
    const report = { state: "signed_in", method: "vertex", checked_at: 1700000000 } as const;
    const rows = api.listDaemonDetails();
    transport.deliver({
      id: lastId(),
      type: "daemon_details",
      rows: [
        { id: "d1", name: "box", status: "online", kind: "kubernetes", protocol_version: 114, last_seen: 1, capabilities: [], claude_state: report },
        { id: "d2", name: "mac", status: "online", kind: "kubernetes", protocol_version: 113, last_seen: 1, capabilities: [] },
      ],
    });
    const [a, b] = await rows;
    expect(a?.claudeState).toEqual(report);
    expect(b).not.toHaveProperty("claudeState");

    const refreshed = api.refreshClaudeState(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "refresh_claude_state", daemon: "d1" });
    const fresh = { state: "signed_out", checked_at: 1700000300 } as const;
    transport.deliver({ id: lastId(), type: "claude_state", report: fresh });
    await expect(refreshed).resolves.toEqual(fresh);
  });

  it("lists the tasks a daemon restart interrupted and restarts one (#2126 M9)", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listInterruptedTasks();
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_interrupted_tasks" });
    transport.deliver({ id: lastId(), type: "interrupted_tasks", tasks: [{ daemon: "d1", task: "location:p#w", project: "p", dir: "w" }] });
    await expect(rows).resolves.toEqual([{ daemon: "d1", task: "location:p#w", project: "p", dir: "w" }]);
    const done = api.restartTask(d1, "location:p#w");
    expect(transport.sent.at(-1)).toMatchObject({ type: "restart_task", daemon: "d1", task: "location:p#w" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(done).resolves.toBeUndefined();
  });

  it("reads and replaces the daemon-wide allowlist and passes a refusal through", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getDaemonEnvAllowlist(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "get_daemon_env_allowlist", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "daemon_env_allowlist", editable: true, names: ["A_VAR"] });
    await expect(read).resolves.toEqual({ editable: true, names: ["A_VAR"] });
    const written = api.setDaemonEnvAllowlist(d1, ["A_VAR", "B_VAR"]);
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_daemon_env_allowlist", daemon: "d1", names: ["A_VAR", "B_VAR"] });
    transport.deliver({ id: lastId(), type: "daemon_env_allowlist", editable: true, names: ["A_VAR", "B_VAR"] });
    await expect(written).resolves.toEqual({ editable: true, names: ["A_VAR", "B_VAR"] });
    const refused = api.setDaemonEnvAllowlist(d1, ["GH_TOKEN"]);
    transport.deliver({ id: lastId(), type: "error", code: "env_reserved", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("env_reserved"));
  });
});

