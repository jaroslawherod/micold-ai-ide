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

  it("keeps a user's last identity", async () => {
    const api = createMockApi().api.orchestrator;
    await expect(api.unlinkIdentity("github", "1")).rejects.toEqual(new ApiError("refused", "last_identity"));
    await expect(api.unlinkIdentity("github", "9")).rejects.toEqual(new ApiError("refused", "unknown_identity"));
  });
});
