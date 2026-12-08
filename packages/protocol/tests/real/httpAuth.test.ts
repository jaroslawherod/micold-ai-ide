// #1733 M3 (T030; FR-004, FR-007, FR-022): the real provider sign-in in the client, against a fetch
// stub: PKCE, the redirect round trip, the silent refresh at 80% of `expires_in`, every refusal as
// a typed failure, and no token in web storage.
import { createHttpAuth, type HttpAuthEnv } from "../../src/real/httpAuth";
import { isAuthFailure, type AuthSession } from "../../src/api";

type Reply = { status: number; body?: unknown };
type Call = { method: string; path: string; body?: unknown; credentials: string };

// RFC 7636 appendix B: this verifier's S256 challenge is the second string.
const VERIFIER = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const CHALLENGE = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
const ORIGIN = "https://app.test";

function rig(page: string, routes: Record<string, Reply | (() => Reply)>) {
  const calls: Call[] = [];
  const timers: { fn: () => void; ms: number; live: boolean }[] = [];
  const navigations: string[] = [];
  const replaced: string[] = [];
  const storage = new Map<string, string>();
  let url = page;
  const env: HttpAuthEnv = {
    fetch: async (target, init) => {
      const path = target.replace("http://orch.test", "");
      calls.push({ method: init.method, path, body: init.body === undefined ? undefined : JSON.parse(init.body), credentials: init.credentials });
      const entry = routes[`${init.method} ${path}`];
      const reply = typeof entry === "function" ? entry() : entry;
      if (!reply) throw new TypeError("network down");
      return { ok: reply.status < 400, status: reply.status, json: async () => reply.body };
    },
    pageUrl: () => url,
    replaceUrl: (next) => {
      replaced.push(next);
      url = new URL(next, url).toString();
    },
    navigate: (to) => navigations.push(to),
    store: { get: (k) => storage.get(k) ?? null, set: (k, v) => void storage.set(k, v), remove: (k) => void storage.delete(k) },
    randomBytes: () => Uint8Array.from(atob(VERIFIER.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)),
    sha256: async (text) => new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))),
    setTimeout: (fn, ms) => timers.push({ fn, ms, live: true }) - 1,
    clearTimeout: (h) => void (timers[h as number]!.live = false),
  };
  const sessions: AuthSession[] = [];
  const auth = createHttpAuth({ apiBase: "http://orch.test", env, onSession: (s) => sessions.push(s) });
  return { auth, calls, timers, navigations, replaced, storage, sessions, setUrl: (u: string) => (url = u) };
}

const PROVIDERS: Reply = { status: 200, body: [{ id: "github", name: "GitHub" }, { id: "google", name: "Google" }] };
const ISSUED: Reply = { status: 200, body: { access_token: "access-1", expires_in: 900 } };
const sign = `${ORIGIN}/sign-in`;
const settle = () => new Promise((r) => setTimeout(r, 0));
/** Waits for `done` (the S256 digest is computed off the event loop, so one tick is not enough). */
async function until(done: () => boolean): Promise<void> {
  for (let i = 0; i < 500 && !done(); i++) await new Promise((r) => setTimeout(r, 2));
  expect(done()).toBe(true);
}

describe("provider list", () => {
  it("offers the configured providers the orchestrator names", async () => {
    const { auth, calls } = rig(sign, { "GET /auth/providers": PROVIDERS });
    expect(await auth.listProviders()).toEqual([
      { id: "github", name: "GitHub", configured: true },
      { id: "google", name: "Google", configured: true },
    ]);
    expect(calls).toEqual([{ method: "GET", path: "/auth/providers", body: undefined, credentials: "include" }]);
  });

  it("offers the local sign-in when no provider is configured", async () => {
    const { auth } = rig(sign, { "GET /auth/providers": { status: 200, body: [] } });
    expect((await auth.listProviders()).map((p) => p.id)).toEqual(["local"]);
  });

  it("fails when the orchestrator cannot be reached, so the page offers a retry", async () => {
    const { auth } = rig(sign, {});
    await expect(auth.listProviders()).rejects.toThrow();
  });
});

describe("the local sign-in (#2270)", () => {
  const empty: Reply = { status: 200, body: [] };
  const local = (page: string, routes: Record<string, Reply>) => rig(page, { "GET /auth/providers": empty, ...routes });

  it("redeems the link in the page URL, drops it from the URL and signs in", async () => {
    const { auth, calls, replaced } = local(`${sign}?link=tok-1`, { "POST /auth/local": ISSUED });
    expect(isAuthFailure(await auth.signIn("local"))).toBe(false);
    expect(calls.find((c) => c.path === "/auth/local")?.body).toEqual({ token: "tok-1" });
    expect(replaced).toEqual(["/sign-in"]);
  });

  it("says a presented link was used or expired when the orchestrator refuses it", async () => {
    const { auth } = local(`${sign}?link=tok-1`, { "POST /auth/local": { status: 401, body: { error: "refused" } } });
    expect(await auth.signIn("local")).toEqual({ failure: "linkUsed" });
  });

  it("says there is no link when the URL has none and there is no session to renew", async () => {
    const { auth, calls } = local(sign, { "POST /auth/refresh": { status: 401, body: { error: "refused" } } });
    expect(await auth.signIn("local")).toEqual({ failure: "noLink" });
    expect(calls.some((c) => c.path === "/auth/local")).toBe(false);
  });

  it("signs in from the cookie of an earlier sign-in when the URL has no link", async () => {
    const { auth } = local(sign, { "POST /auth/refresh": ISSUED });
    expect(isAuthFailure(await auth.signIn("local"))).toBe(false);
  });
});

describe("starting a sign-in", () => {
  it("sends the PKCE challenge and the redirect URI, keeps the verifier for the way back and goes to the provider", async () => {
    const { auth, calls, navigations, storage } = rig(`${sign}?returnTo=%2Fsessions%2Fs1`, {
      "GET /auth/providers": PROVIDERS,
      "POST /auth/start": { status: 200, body: { authorize_url: "https://idp.test/authorize?state=s" } },
    });
    await auth.listProviders();
    void auth.signIn("github", { invite: "inv-1", returnTo: "/sessions/s1" });
    await until(() => navigations.length > 0);
    expect(calls[1]).toEqual({
      method: "POST",
      path: "/auth/start",
      body: { provider: "github", redirect_uri: sign, code_challenge: CHALLENGE, invite: "inv-1" },
      credentials: "include",
    });
    expect(navigations).toEqual(["https://idp.test/authorize?state=s"]);
    const pending = JSON.parse([...storage.values()][0]!);
    expect(pending).toMatchObject({ verifier: VERIFIER, providerId: "github", providerName: "GitHub", returnTo: "/sessions/s1", invite: "inv-1" });
  });

  it("sends no invite when none was given", async () => {
    const { auth, calls, navigations } = rig(sign, { "POST /auth/start": { status: 200, body: { authorize_url: "https://idp.test/a" } } });
    void auth.signIn("google");
    await until(() => navigations.length > 0);
    expect(calls[0]!.body).not.toHaveProperty("invite");
  });

  it.each([
    [429, "rateLimited"],
    [400, "failed"],
    [401, "refused"],
    [500, "failed"],
  ])("answers %i with the failure %s and goes nowhere", async (status, failure) => {
    const { auth, navigations, storage } = rig(sign, { "POST /auth/start": { status, body: { error: "refused" } } });
    expect(await auth.signIn("github")).toEqual({ failure });
    expect(navigations).toEqual([]);
    expect(storage.size).toBe(0);
  });

  it("fails when the orchestrator cannot be reached", async () => {
    const { auth } = rig(sign, {});
    expect(await auth.signIn("github")).toEqual({ failure: "failed" });
  });
});

describe("finishing a sign-in", () => {
  const pending = (extra = {}) => JSON.stringify({ verifier: VERIFIER, providerId: "github", providerName: "GitHub", ...extra });

  it("has nothing to finish on a plain visit", async () => {
    const { auth, calls } = rig(sign, {});
    expect(await auth.completeSignIn()).toBeNull();
    expect(calls).toEqual([]);
  });

  it("exchanges the code with the verifier, adopts the session in memory and removes every trace", async () => {
    const r = rig(`${sign}?auth_code=code-1`, { "POST /auth/token": ISSUED });
    r.storage.set("micold.signin", pending({ returnTo: "/sessions/s1" }));
    const done = await r.auth.completeSignIn();
    if (!done || isAuthFailure(done)) throw new Error("expected a session");
    expect(done.returnTo).toBe("/sessions/s1");
    expect(done.session.accessToken).toBe("access-1");
    expect(r.auth.currentSession()).toBe(done.session);
    expect(r.calls).toEqual([{ method: "POST", path: "/auth/token", body: { auth_code: "code-1", code_verifier: VERIFIER }, credentials: "include" }]);
    expect(r.replaced).toEqual(["/sign-in"]);
    expect(r.storage.size).toBe(0);
    expect(r.sessions).toEqual([done.session]);
  });

  it.each([
    ["refused", undefined, "uninvited"],
    ["refused", "inv-1", "invalidInvite"],
    ["cancelled", undefined, "cancelled"],
    ["failed", undefined, "failed"],
    ["something-else", undefined, "failed"],
  ])("maps the provider's %s (invite presented: %s) to %s and starts no session", async (error, invite, failure) => {
    const r = rig(`${sign}?error=${error}`, {});
    r.storage.set("micold.signin", pending({ invite, returnTo: "/settings" }));
    expect(await r.auth.completeSignIn()).toEqual({ failure, providerId: "github", providerName: "GitHub", resume: { invite, returnTo: "/settings" } });
    expect(r.replaced).toEqual(["/sign-in"]);
    expect(r.storage.size).toBe(0);
    expect(r.auth.currentSession()).toBeNull();
  });

  it.each([
    [401, "expired"],
    [429, "rateLimited"],
    [500, "failed"],
  ])("answers a token exchange status of %i with %s", async (status, failure) => {
    const r = rig(`${sign}?auth_code=code-1`, { "POST /auth/token": { status, body: { error: "refused" } } });
    r.storage.set("micold.signin", pending());
    expect(await r.auth.completeSignIn()).toEqual({ failure, providerId: "github", providerName: "GitHub", resume: {} });
    expect(r.storage.size).toBe(0);
  });

  it("calls a return with no sign-in under way expired, and asks the orchestrator nothing", async () => {
    const r = rig(`${sign}?auth_code=code-1`, {});
    expect(await r.auth.completeSignIn()).toEqual({ failure: "expired" });
    expect(r.calls).toEqual([]);
  });
});

describe("keeping the session", () => {
  async function signedIn() {
    const r = rig(`${sign}?auth_code=code-1`, { "POST /auth/token": ISSUED, "POST /auth/refresh": () => ({ status: 200, body: { access_token: "access-2", expires_in: 900 } }) });
    r.storage.set("micold.signin", JSON.stringify({ verifier: VERIFIER, providerId: "github", providerName: "GitHub" }));
    await r.auth.completeSignIn();
    return r;
  }

  it("renews silently at 80% of the token's life and tells the socket", async () => {
    const r = await signedIn();
    expect(r.timers.filter((t) => t.live).map((t) => t.ms)).toEqual([720_000]);
    r.timers.find((t) => t.live)!.fn();
    await settle();
    expect(r.calls.at(-1)).toMatchObject({ method: "POST", path: "/auth/refresh" });
    expect(r.auth.currentSession()?.accessToken).toBe("access-2");
    expect(r.sessions).toHaveLength(2);
    expect(r.timers.filter((t) => t.live).map((t) => t.ms)).toEqual([720_000]);
  });

  it("loses the session, and says so, when the orchestrator refuses the renewal", async () => {
    const r = rig(`${sign}?auth_code=code-1`, { "POST /auth/token": ISSUED, "POST /auth/refresh": { status: 401, body: { error: "refused" } } });
    r.storage.set("micold.signin", JSON.stringify({ verifier: VERIFIER, providerId: "github", providerName: "GitHub" }));
    await r.auth.completeSignIn();
    const lost = jest.fn();
    r.auth.onSessionLost(lost);
    r.timers.find((t) => t.live)!.fn();
    await settle();
    expect(lost).toHaveBeenCalledTimes(1);
    expect(r.auth.currentSession()).toBeNull();
  });

  it("restores a session from the refresh cookie on a reload", async () => {
    const r = rig(sign, { "POST /auth/refresh": ISSUED });
    const restored = await r.auth.restoreSession();
    expect(restored?.accessToken).toBe("access-1");
    expect(r.calls).toEqual([{ method: "POST", path: "/auth/refresh", body: undefined, credentials: "include" }]);
    expect(r.sessions).toHaveLength(1);
  });

  it.each([[401], [500]])("restores nothing when the refresh answers %i", async (status) => {
    const r = rig(sign, { "POST /auth/refresh": { status, body: { error: "refused" } } });
    expect(await r.auth.restoreSession()).toBeNull();
    expect(r.auth.currentSession()).toBeNull();
  });

  it("does not look for a cookie while a provider's return is being finished", async () => {
    const r = rig(`${sign}?auth_code=code-1`, {});
    expect(await r.auth.restoreSession()).toBeNull();
    expect(r.calls).toEqual([]);
  });

  it("never writes the access token to web storage or the URL", async () => {
    const r = await signedIn();
    expect([...r.storage.values()].join("|")).not.toContain("access-1");
    expect(r.replaced.join("|")).not.toContain("access-1");
    expect(JSON.stringify(r.auth.currentSession())).not.toContain("access-1");
  });

  it("signs out by clearing the cookie and the timer", async () => {
    const r = await signedIn();
    await r.auth.signOut();
    expect(r.calls.at(-1)).toMatchObject({ method: "POST", path: "/auth/logout" });
    expect(r.auth.currentSession()).toBeNull();
    expect(r.timers.filter((t) => t.live)).toEqual([]);
  });
});
