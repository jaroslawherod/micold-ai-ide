// The signed-in caller's role as the real client knows it (#1736 FR-001, FR-002; data-model
// *Caller role*).
import { mayChange, type CallerRole } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const user = (role: unknown) => ({ id: "u1", name: "Ada", role });

function setup() {
  const transport = new FakeTransport();
  const clock = new FakeClock();
  const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
  const seen: CallerRole[] = [];
  api.caller.subscribe((role) => seen.push(role));
  void api.getSnapshot().catch(() => undefined);
  transport.accept();
  return { transport, clock, api, seen };
}

describe("caller role (real client)", () => {
  it("is unknown before auth_ok", () => {
    const { api, seen } = setup();
    expect(api.caller.get()).toBe("unknown");
    expect(seen).toEqual([]);
  });

  it("follows auth_ok's user role and notifies subscribers", () => {
    const { api, transport, seen } = setup();
    transport.deliver({ type: "auth_ok", user: user("viewer") });
    expect(api.caller.get()).toBe("viewer");
    expect(seen).toEqual(["viewer"]);
  });

  it("follows role_changed and notifies subscribers", () => {
    const { api, transport, seen } = setup();
    transport.deliver({ type: "auth_ok", user: user("viewer") });
    transport.deliver({ type: "role_changed", role: "operator" });
    expect(api.caller.get()).toBe("operator");
    transport.deliver({ type: "role_changed", role: "viewer" });
    expect(api.caller.get()).toBe("viewer");
    expect(seen).toEqual(["viewer", "operator", "viewer"]);
  });

  it("forgets the role on sign-out, so the next user starts unknown", () => {
    const { api, transport, seen } = setup();
    transport.deliver({ type: "auth_ok", user: user("owner") });
    api.deauthenticated();
    expect(api.caller.get()).toBe("unknown");
    expect(seen).toEqual(["owner", "unknown"]);
  });

  it("gives unknown for an unrecognised role string", () => {
    const { api, transport } = setup();
    transport.deliver({ type: "auth_ok", user: user("owner") });
    transport.deliver({ type: "role_changed", role: "admin" });
    expect(api.caller.get()).toBe("unknown");
    transport.deliver({ type: "auth_ok", user: user("superuser") });
    expect(api.caller.get()).toBe("unknown");
  });

  it("gives unknown for an auth_ok without a role", () => {
    const { api, transport } = setup();
    transport.deliver({ type: "role_changed", role: "owner" });
    transport.deliver({ type: "auth_ok", user: { id: "u1", name: "Ada" } });
    expect(api.caller.get()).toBe("unknown");
    transport.deliver({ type: "role_changed", role: "owner" });
    transport.deliver({ type: "auth_ok" });
    expect(api.caller.get()).toBe("unknown");
  });

  it("keeps the role across a socket drop and reconnect until the next auth_ok", () => {
    const { api, transport, clock } = setup();
    transport.deliver({ type: "auth_ok", user: user("operator") });
    transport.drop();
    expect(api.caller.get()).toBe("operator");
    clock.advance(clock.pending()[0]!);
    transport.accept();
    expect(api.caller.get()).toBe("operator");
    transport.deliver({ type: "auth_ok", user: user("viewer") });
    expect(api.caller.get()).toBe("viewer");
  });

  it("starts a new API instance at unknown", () => {
    const first = setup();
    first.transport.deliver({ type: "auth_ok", user: user("owner") });
    expect(setup().api.caller.get()).toBe("unknown");
  });

  it("stops notifying after unsubscribe", () => {
    const { api, transport } = setup();
    const seen: CallerRole[] = [];
    const off = api.caller.subscribe((role) => seen.push(role));
    off();
    transport.deliver({ type: "auth_ok", user: user("owner") });
    expect(seen).toEqual([]);
  });
});

describe("mayChange", () => {
  it.each<[CallerRole, boolean]>([
    ["owner", true],
    ["operator", true],
    ["viewer", false],
    ["unknown", false],
  ])("%s may change: %s", (role, expected) => {
    expect(mayChange(role)).toBe(expected);
  });
});
