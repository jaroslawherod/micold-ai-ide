// #1733 M1 (FR-002, FR-006, FR-007, FR-015): the real client signs its socket in with a first
// `auth` frame, and the local sign-in redeems the one-time link and keeps the token in memory.
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { createLocalAuth, LINK_PARAM, type LocalAuthEnv } from "../../src/real/localAuth";
import { httpBase } from "../../src/real";
import { isAuthFailure, type AuthSession } from "../../src/api";
import { FakeClock, FakeTransport } from "../fakes";

const wireSnapshot = (seq: number) => ({
  epoch: 7,
  seq,
  daemons: [{ id: "d1", name: "local", status: "online" }],
  projects: [],
  locations: [],
  sessions: [],
});

function socketSetup(initialToken: string | undefined) {
  let token = initialToken;
  const transport = new FakeTransport();
  const clock = new FakeClock();
  const api = new RealOrchestratorApi(transport, clock, { random: () => 1, accessToken: () => token });
  return { transport, clock, api, setToken: (t: string | undefined) => (token = t) };
}

describe("RealOrchestratorApi socket sign-in", () => {
  it("sends the auth frame first and nothing before it", () => {
    const { transport, api } = socketSetup("tok-1");
    api.start();
    expect(transport.opens).toBe(1);
    expect(transport.sent).toEqual([]);
    transport.accept();
    expect(transport.sent).toEqual([
      { type: "auth", token: "tok-1" },
      { id: 1, type: "subscribe" },
    ]);
  });

  it("does not open the socket until the sign-in has a token", () => {
    const { transport, api, setToken } = socketSetup(undefined);
    api.start();
    expect(transport.opens).toBe(0);
    expect(api.connection.get()).toEqual({ kind: "connecting" });
    api.authenticated();
    expect(transport.opens).toBe(0); // still no token
    setToken("tok-1");
    api.authenticated();
    expect(transport.opens).toBe(1);
    api.authenticated(); // a second call opens nothing more
    expect(transport.opens).toBe(1);
  });

  it("reconnects after a refresh with the new token and resumes by sequence", () => {
    const { transport, clock, api, setToken } = socketSetup("tok-1");
    api.start();
    transport.accept();
    transport.deliver({ type: "auth_ok", user: { id: "u1", name: "owner", role: "owner" } });
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 10, snapshot: wireSnapshot(10) });
    expect(api.connection.get()).toEqual({ kind: "connected" });
    // The access token expired: the server closes 4401; the client has refreshed meanwhile.
    setToken("tok-2");
    transport.drop(false, { code: 4401 });
    expect(api.connection.get().kind).toBe("reconnecting");
    clock.advance(60_000);
    expect(transport.opens).toBe(2);
    transport.sent.length = 0;
    transport.accept();
    expect(transport.sent).toEqual([
      { type: "auth", token: "tok-2" },
      { id: 2, type: "subscribe", since: { epoch: 7, seq: 10 } },
    ]);
  });

  it("sends a renewal frame on an open socket instead of reconnecting", () => {
    const { transport, api, setToken } = socketSetup("tok-1");
    api.start();
    transport.accept();
    transport.deliver({ type: "auth_ok", user: { id: "u1", name: "owner", role: "owner" } });
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 10, snapshot: wireSnapshot(10) });
    transport.sent.length = 0;
    setToken("tok-2");
    api.authenticated();
    expect(transport.sent).toEqual([{ type: "auth", token: "tok-2" }]);
    expect(transport.opens).toBe(1);
  });

  it("closes on deauthenticated and opens again with the next sign-in", () => {
    const { transport, api, setToken } = socketSetup("tok-1");
    api.start();
    transport.accept();
    setToken(undefined);
    api.deauthenticated();
    expect(transport.closes).toBe(1);
    expect(api.connection.get()).toEqual({ kind: "connecting" });
    setToken("tok-3");
    api.authenticated();
    expect(transport.opens).toBe(2);
  });

  it("sends no auth frame when it was given no token source", () => {
    const transport = new FakeTransport();
    const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
    api.start();
    transport.accept();
    expect(transport.sent).toEqual([{ id: 1, type: "subscribe" }]);
  });
});

interface Call {
  url: string;
  init: { method: string; credentials: string; headers?: Record<string, string>; body?: string };
}

function authSetup(href: string | undefined, answers: { ok: boolean; status?: number; json?: unknown }[]) {
  const calls: Call[] = [];
  const replaced: string[] = [];
  const timers: { fn: () => void; ms: number }[] = [];
  const queue = [...answers];
  const env: LocalAuthEnv = {
    fetch: async (url, init) => {
      calls.push({ url, init });
      const answer = queue.shift();
      if (!answer) throw new Error("network down");
      return { ok: answer.ok, status: answer.status, json: async () => answer.json };
    },
    pageUrl: () => href,
    replaceUrl: (url) => replaced.push(url),
    setTimeout: (fn, ms) => timers.push({ fn, ms }) - 1,
    clearTimeout: () => undefined,
  };
  const sessions: AuthSession[] = [];
  const signedOut: number[] = [];
  const auth = createLocalAuth({ apiBase: "http://127.0.0.1:8730", env, onSession: (s) => sessions.push(s), onSignedOut: () => signedOut.push(1) });
  return { signedOut, auth, calls, replaced, timers, sessions };
}

const issued = (token: string) => ({ ok: true, json: { access_token: token, expires_in: 900 } });

describe("createLocalAuth", () => {
  it("redeems the link in the page URL with credentials and returns the redeemed token", async () => {
    const { auth, calls, replaced, sessions } = authSetup(`http://127.0.0.1:8731/projects?${LINK_PARAM}=abc&x=1#top`, [issued("access-1")]);
    const session = await auth.signIn("local");
    if (isAuthFailure(session)) throw new Error("refused");
    expect(session.accessToken).toBe("access-1");
    expect(calls).toHaveLength(1);
    expect(calls[0]).toEqual({
      url: "http://127.0.0.1:8730/auth/local",
      init: { method: "POST", credentials: "include", headers: { "content-type": "application/json" }, body: JSON.stringify({ token: "abc" }) },
    });
    // The parameter leaves the URL, the rest stays.
    expect(replaced).toEqual(["/projects?x=1#top"]);
    expect(sessions).toHaveLength(1);
    expect(auth.currentSession()).toBe(session);
    // The token is not enumerable: no serialisation reveals it (FR-007).
    expect(JSON.stringify(session)).not.toContain("access-1");
  });

  it("retries a renewal the server could not answer, and keeps the session", async () => {
    const { auth, timers, sessions, signedOut } = authSetup("http://x/?link=a", [issued("access-1"), { ok: false, status: 503 }, issued("access-2")]);
    await auth.signIn("local");
    timers[0]?.fn();
    await new Promise((r) => setTimeout(r, 0));
    expect(timers[1]?.ms).toBe(5_000);
    expect(auth.currentSession()?.accessToken).toBe("access-1");
    timers[1]?.fn();
    await new Promise((r) => setTimeout(r, 0));
    expect(sessions.map((s) => s.accessToken)).toEqual(["access-1", "access-2"]);
    expect(signedOut).toEqual([]);
  });

  it("tells the app it is signed out when the user signs out", async () => {
    const { auth, signedOut } = authSetup("http://x/?link=a", [issued("access-1"), { ok: true }]);
    await auth.signIn("local");
    await auth.signOut();
    expect(signedOut).toEqual([1]);
  });

  it("is told the link was used or expired when the orchestrator refuses the link, and still drops it from the URL", async () => {
    const { auth, replaced } = authSetup("http://127.0.0.1:8731/?link=used", [{ ok: false, status: 401 }]);
    expect(await auth.signIn("local")).toEqual({ failure: "linkUsed" });
    expect(replaced).toEqual(["/"]);
    expect(auth.currentSession()).toBeNull();
  });

  it("tries the refresh cookie when the page has no link, and is told there is no link without one", async () => {
    const withCookie = authSetup("http://127.0.0.1:8731/", [issued("access-2")]);
    const session = await withCookie.auth.signIn("local");
    expect(isAuthFailure(session)).toBe(false);
    expect(withCookie.calls[0]?.url).toBe("http://127.0.0.1:8730/auth/refresh");
    expect(withCookie.calls[0]?.init.credentials).toBe("include");
    const without = authSetup("http://127.0.0.1:8731/", [{ ok: false, status: 401 }]);
    expect(await without.auth.signIn("local")).toEqual({ failure: "noLink" });
    expect(await without.auth.signIn("github")).toEqual({ failure: "refused" });
  });

  it("reports a failed sign-in, not a spent link, for a reply that is not a token, a network or server failure, or an Origin refusal", async () => {
    const odd = authSetup("http://x/?link=a", [{ ok: true, status: 200, json: { nope: 1 } }]);
    expect(await odd.auth.signIn("local")).toEqual({ failure: "failed" });
    const down = authSetup("http://x/?link=a", []);
    expect(await down.auth.signIn("local")).toEqual({ failure: "failed" });
    const unavailable = authSetup("http://x/", [{ ok: false, status: 503 }]);
    expect(await unavailable.auth.signIn("local")).toEqual({ failure: "failed" });
    const origin = authSetup("http://x/?link=a", [{ ok: false, status: 403 }]);
    expect(await origin.auth.signIn("local")).toEqual({ failure: "failed" });
    const limited = authSetup("http://x/?link=a", [{ ok: false, status: 429 }]);
    expect(await limited.auth.signIn("local")).toEqual({ failure: "rateLimited" });
  });

  it("renews the token at 80% of its life and reports a session lost when the renewal is refused", async () => {
    const { auth, timers, sessions, calls } = authSetup("http://x/?link=a", [issued("access-1"), issued("access-2"), { ok: false }]);
    await auth.signIn("local");
    expect(timers.map((t) => t.ms)).toEqual([720_000]);
    const lost: number[] = [];
    auth.onSessionLost(() => lost.push(1));
    timers[0]?.fn();
    await new Promise((r) => setTimeout(r, 0));
    expect(calls[1]?.url).toBe("http://127.0.0.1:8730/auth/refresh");
    expect(sessions.map((s) => s.accessToken)).toEqual(["access-1", "access-2"]);
    expect(auth.currentSession()?.accessToken).toBe("access-2");
    timers[1]?.fn();
    await new Promise((r) => setTimeout(r, 0));
    expect(lost).toEqual([1]);
    expect(auth.currentSession()).toBeNull();
  });

  it("signs out through the orchestrator and forgets the session", async () => {
    const { auth, calls } = authSetup("http://x/?link=a", [issued("access-1"), { ok: true }]);
    await auth.signIn("local");
    await auth.signOut();
    expect(calls[1]?.url).toBe("http://127.0.0.1:8730/auth/logout");
    expect(auth.currentSession()).toBeNull();
  });

  it("offers the one local provider", async () => {
    const { auth } = authSetup(undefined, []);
    expect(await auth.listProviders()).toEqual([{ id: "local", name: "Local orchestrator", configured: true }]);
  });
});

describe("httpBase", () => {
  it("maps the socket address to the HTTP origin", () => {
    expect(httpBase("ws://127.0.0.1:8730/api/ws")).toBe("http://127.0.0.1:8730");
    expect(httpBase("wss://orch.example/api/ws")).toBe("https://orch.example");
  });
});
