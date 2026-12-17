// #1729 M3 (FR-019, FR-022): enrollment tokens and daemon revocation on the real client, over a fake socket.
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

describe("RealOrchestratorApi enrollment (#1729)", () => {
  it("creates a token with the wire names and maps the reply", async () => {
    const { api, transport, lastId } = await connected();
    const created = api.createEnrollmentToken({ ttlSeconds: 600, label: "box", boundDaemonId: "d9" });
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_enrollment_token", ttl_seconds: 600, label: "box", bound_daemon_id: "d9" });
    transport.deliver({
      id: lastId(),
      type: "enrollment_token_created",
      token_id: "t1",
      token: "mce_x",
      expires_at: 1700000600,
      url: "https://o.example",
      enroll_url: "https://o.example/v1/enroll",
      ca_sha256: "ab",
      command: "micold-daemon enroll",
      config_line: "[orchestrator]",
    });
    await expect(created).resolves.toEqual({ tokenId: "t1", token: "mce_x", expiresAt: 1700000600, url: "https://o.example", enrollUrl: "https://o.example/v1/enroll", caSha256: "ab", command: "micold-daemon enroll", configLine: "[orchestrator]" });
  });

  it("sends no optional field it was not given", async () => {
    const { api, transport } = await connected();
    void api.createEnrollmentToken().catch(() => undefined);
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "create_enrollment_token" });
  });

  it("lists tokens, the daemon of a used one and no secret", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listEnrollmentTokens();
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_enrollment_tokens" });
    transport.deliver({
      id: lastId(),
      type: "enrollment_tokens",
      tokens: [
        { token_id: "t2", state: "redeemed", created_by: "client:owner", created_at: 5, expires_at: 9, label: "box", used_by_daemon: "d9" },
        { token_id: "t1", state: "pending", created_at: 4, expires_at: 8 },
      ],
    });
    await expect(rows).resolves.toEqual([
      { tokenId: "t2", state: "redeemed", createdBy: "client:owner", createdAt: 5, expiresAt: 9, label: "box", usedByDaemon: "d9" },
      { tokenId: "t1", state: "pending", createdAt: 4, expiresAt: 8 },
    ]);
  });

  it("answers forbidden and not_pending as the orchestrator says", async () => {
    const { api, transport, lastId } = await connected();
    const list = api.listEnrollmentTokens();
    transport.deliver({ id: lastId(), type: "error", code: "forbidden", message: "x" });
    await expect(list).rejects.toMatchObject({ code: "forbidden" });
    const revoke = api.revokeEnrollmentToken("t1");
    expect(transport.sent.at(-1)).toMatchObject({ type: "revoke_enrollment_token", token_id: "t1" });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_pending", message: "x" });
    await expect(revoke).rejects.toEqual(new ApiError("refused", "not_pending"));
  });

  it("revokes a daemon with its reason, and reads a certificate state in the details", async () => {
    const { api, transport, lastId } = await connected();
    const revoked = api.revokeDaemon(daemonId("d1"), "lost");
    expect(transport.sent.at(-1)).toMatchObject({ type: "revoke_daemon", daemon_id: "d1", reason: "lost" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(revoked).resolves.toBeUndefined();

    const rows = api.listDaemonDetails();
    transport.deliver({
      id: lastId(),
      type: "daemon_details",
      rows: [
        { id: "d1", name: "a", status: "online", kind: "kubernetes", protocol_version: 99, last_seen: 0, capabilities: [], cert: { state: "valid", expires_at: 1700086400 } },
        { id: "d2", name: "b", status: "online", kind: "kubernetes", protocol_version: 99, last_seen: 0, capabilities: [], cert: { state: "revoked" } },
      ],
    });
    const [a, b] = await rows;
    expect(a?.cert).toEqual({ state: "valid", expiresAt: 1700086400 });
    expect(b?.cert).toEqual({ state: "revoked" });
  });
});
