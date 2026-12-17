// #1733 M4 (FR-012, FR-018, FR-023): the owner's user operations on the real client, over a fake socket,
// and the same rules in the mock.
import { ApiError } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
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

describe("RealOrchestratorApi user operations (#1733 M4)", () => {
  it("creates an invite with the wire names and maps the reply", async () => {
    const { api, transport, lastId } = await connected();
    const created = api.createInvite({ role: "operator", email: "a@example.com", ttlSeconds: 3600 });
    expect(transport.sent.at(-1)).toMatchObject({ type: "invite_create", role: "operator", email: "a@example.com", ttl_seconds: 3600 });
    transport.deliver({ id: lastId(), type: "invite_created", token: "inv_x", expires_at: 1700003600 });
    await expect(created).resolves.toEqual({ token: "inv_x", expiresAt: 1700003600 });
  });

  it("sends no optional invite field it was not given", async () => {
    const { api, transport } = await connected();
    void api.createInvite({ role: "viewer" }).catch(() => undefined);
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "invite_create", role: "viewer" });
  });

  it("changes a role, removes a user and unlinks an identity", async () => {
    const { api, transport, lastId } = await connected();
    const role = api.setUserRole("u2", "owner");
    expect(transport.sent.at(-1)).toMatchObject({ type: "user_set_role", user: "u2", role: "owner" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(role).resolves.toBeUndefined();
    const removed = api.removeUser("u2");
    expect(transport.sent.at(-1)).toMatchObject({ type: "user_remove", user: "u2" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(removed).resolves.toBeUndefined();
    const unlinked = api.unlinkIdentity("github", "7");
    expect(transport.sent.at(-1)).toMatchObject({ type: "identity_unlink", provider: "github", subject: "7" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(unlinked).resolves.toBeUndefined();
  });

  it("answers forbidden and the refusals as the orchestrator says", async () => {
    const { api, transport, lastId } = await connected();
    const forbidden = api.createInvite({ role: "viewer" });
    transport.deliver({ id: lastId(), type: "error", code: "forbidden", message: "x" });
    await expect(forbidden).rejects.toMatchObject({ code: "forbidden" });
    for (const [call, reason] of [
      [() => api.setUserRole("u1", "viewer"), "last_owner"],
      [() => api.removeUser("u1"), "last_owner"],
      [() => api.removeUser("nobody"), "unknown_user"],
      [() => api.unlinkIdentity("github", "7"), "last_identity"],
    ] as const) {
      const pending = call();
      transport.deliver({ id: lastId(), type: "error", code: "refused", reason, message: "x" });
      await expect(pending).rejects.toEqual(new ApiError("refused", reason));
    }
  });

  it("answers an unexpected reply as internal", async () => {
    const { api, transport, lastId } = await connected();
    const invite = api.createInvite({ role: "viewer" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(invite).rejects.toMatchObject({ code: "internal" });
    for (const call of [() => api.setUserRole("u", "viewer"), () => api.removeUser("u"), () => api.unlinkIdentity("github", "1")]) {
      const pending = call();
      transport.deliver({ id: lastId(), type: "pong" });
      await expect(pending).rejects.toMatchObject({ code: "internal" });
    }
  });
});

describe("RealOrchestratorApi.listUsers (#1953 M1, FR-001, FR-012)", () => {
  it("asks list_users and maps the rows, the subject only where the wire has one", async () => {
    const { api, transport, lastId } = await connected();
    const listing = api.listUsers();
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "list_users" });
    transport.deliver({
      id: lastId(),
      type: "users",
      rows: [
        { id: "u1", name: "Ann", role: "owner", created_at: 7, identities: [{ provider: "github", email: "a@x.test", verified: true, subject: "42" }] },
        { id: "u2", name: "Bo", role: "viewer", created_at: 9, identities: [{ provider: "google", verified: false }] },
      ],
    });
    await expect(listing).resolves.toEqual([
      { id: "u1", name: "Ann", role: "owner", createdAt: 7, identities: [{ provider: "github", email: "a@x.test", verified: true, subject: "42" }] },
      { id: "u2", name: "Bo", role: "viewer", createdAt: 9, identities: [{ provider: "google", verified: false }] },
    ]);
  });

  it("surfaces forbidden, an unexpected reply as internal, and an old orchestrator as unknown_type", async () => {
    const { api, transport, lastId } = await connected();
    const forbidden = api.listUsers();
    transport.deliver({ id: lastId(), type: "error", code: "forbidden", message: "x" });
    await expect(forbidden).rejects.toMatchObject({ code: "forbidden" });
    const odd = api.listUsers();
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(odd).rejects.toMatchObject({ code: "internal" });
    const old = api.listUsers();
    transport.deliver({ id: lastId(), type: "error", code: "unknown_type", message: "unknown request type list_users" });
    await expect(old).rejects.toMatchObject({ code: "unknown_type" });
  });
});

describe("RealOrchestratorApi.listInvites (#1953 M2, FR-002)", () => {
  it("asks list_invites and maps the rows, with no token anywhere", async () => {
    const { api, transport, lastId } = await connected();
    const listing = api.listInvites();
    expect(transport.sent.at(-1)).toEqual({ id: expect.any(Number), type: "list_invites" });
    transport.deliver({
      id: lastId(),
      type: "invites",
      rows: [
        { id: "i1", role: "operator", email: "a@x.test", created_by: "u1", created_at: 7, expires_at: 90, redeemed: false, expired: false },
        { id: "i2", role: "viewer", created_by: "u1", created_at: 5, expires_at: 9, redeemed: true, expired: false },
      ],
    });
    const rows = await listing;
    expect(rows).toEqual([
      { id: "i1", role: "operator", email: "a@x.test", createdBy: "u1", createdAt: 7, expiresAt: 90, redeemed: false, expired: false },
      { id: "i2", role: "viewer", createdBy: "u1", createdAt: 5, expiresAt: 9, redeemed: true, expired: false },
    ]);
    expect(JSON.stringify(rows)).not.toContain("token");
  });

  it("surfaces forbidden, an unexpected reply as internal, and an old orchestrator as unknown_type", async () => {
    const { api, transport, lastId } = await connected();
    const forbidden = api.listInvites();
    transport.deliver({ id: lastId(), type: "error", code: "forbidden", message: "x" });
    await expect(forbidden).rejects.toMatchObject({ code: "forbidden" });
    const odd = api.listInvites();
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(odd).rejects.toMatchObject({ code: "internal" });
    const old = api.listInvites();
    transport.deliver({ id: lastId(), type: "error", code: "unknown_type", message: "unknown request type list_invites" });
    await expect(old).rejects.toMatchObject({ code: "unknown_type" });
  });

  it("the mock lists what it created, newest first, owner only", async () => {
    const mock = createMockApi();
    const api = mock.api.orchestrator;
    await api.createInvite({ role: "viewer", email: "a@example.com" });
    await api.createInvite({ role: "operator" });
    const rows = await api.listInvites();
    expect(rows.map((r) => r.role)).toEqual(["operator", "viewer"]);
    expect(rows[1]?.email).toBe("a@example.com");
    expect(rows[0]).not.toHaveProperty("email");
    mock.control.setOwner(false);
    await expect(api.listInvites()).rejects.toMatchObject({ code: "forbidden" });
  });
});

describe("the mock's user operations keep the orchestrator's rules (FR-023)", () => {
  it("invites with a range and an email check, owner only", async () => {
    const mock = createMockApi();
    const api = mock.api.orchestrator;
    const invite = await api.createInvite({ role: "viewer", email: "a@example.com" });
    expect(invite.token).toMatch(/^inv_/);
    await expect(api.createInvite({ role: "viewer", ttlSeconds: 1 })).rejects.toEqual(new ApiError("refused", "invalid_ttl"));
    await expect(api.createInvite({ role: "viewer", email: "nope" })).rejects.toEqual(new ApiError("refused", "invalid_email"));
    mock.control.setOwner(false);
    await expect(api.createInvite({ role: "viewer" })).rejects.toMatchObject({ code: "forbidden" });
    await expect(api.setUserRole("u2", "owner")).rejects.toMatchObject({ code: "forbidden" });
    await expect(api.removeUser("u2")).rejects.toMatchObject({ code: "forbidden" });
    await expect(api.unlinkIdentity("github", "1")).rejects.toMatchObject({ code: "forbidden" });
  });

  it("never leaves no owner and knows no stranger", async () => {
    const api = createMockApi().api.orchestrator;
    await expect(api.setUserRole("owner", "viewer")).rejects.toEqual(new ApiError("refused", "last_owner"));
    await expect(api.removeUser("owner")).rejects.toEqual(new ApiError("refused", "last_owner"));
    await expect(api.removeUser("nobody")).rejects.toEqual(new ApiError("refused", "unknown_user"));
    await expect(api.setUserRole("nobody", "viewer")).rejects.toEqual(new ApiError("refused", "unknown_user"));
    await api.setUserRole("u2", "owner");
    await api.setUserRole("owner", "operator");
    await expect(api.removeUser("u2")).rejects.toEqual(new ApiError("refused", "last_owner"));
    await expect(api.removeUser("owner")).resolves.toBeUndefined();
  });

  it("lists the active users, owner only, and drops a removed one", async () => {
    const mock = createMockApi();
    const api = mock.api.orchestrator;
    const rows = await api.listUsers();
    expect(rows.map((u) => [u.id, u.role])).toEqual([["owner", "owner"], ["u2", "viewer"]]);
    expect(rows[0]!.identities[0]).toMatchObject({ provider: "github", subject: "1" });
    expect(rows[1]!.identities[0]!.subject).toBeUndefined();
    await api.removeUser("u2");
    expect((await api.listUsers()).map((u) => u.id)).toEqual(["owner"]);
    mock.control.setOwner(false);
    await expect(api.listUsers()).rejects.toMatchObject({ code: "forbidden" });
  });

  it("keeps a user's last identity", async () => {
    const api = createMockApi().api.orchestrator;
    await expect(api.unlinkIdentity("github", "1")).rejects.toEqual(new ApiError("refused", "last_identity"));
    await expect(api.unlinkIdentity("github", "9")).rejects.toEqual(new ApiError("refused", "unknown_identity"));
  });
});
