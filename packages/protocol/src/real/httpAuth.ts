// The web client's sign-in against the orchestrator's `/auth/*` HTTP API (#1733 M3, FR-004,
// FR-007, FR-022): authorization code with PKCE. `signIn` sends the S256 challenge to `/auth/start`,
// keeps the verifier in this tab's session storage for the way back (it is not a credential:
// without the single-use code it opens nothing) and goes to the provider; the provider returns to
// `<origin>/sign-in?auth_code=` (or `?error=`), where `completeSignIn` trades the code and the
// verifier for the access token at `/auth/token`. The token stays in memory, a timer renews it
// (`tokenSession.ts`), and a reload gets a new one from the refresh cookie (`restoreSession`).
// With no provider configured the one "local" provider of `localAuth.ts` is offered instead.
import type { AuthFailure, AuthService, AuthSession, SignInOptions, SignInReturn } from "../api";
import { LOCAL_PROVIDER_ID, signInLocal } from "./localAuth";
import { browserEnv, createTokenSession, type Answer, type AuthEnv, type TokenSessionOptions } from "./tokenSession";

/** The query parameters a provider's return carries. */
const CODE_PARAM = "auth_code";
const ERROR_PARAM = "error";
/** Where a provider returns to, on this origin; on the orchestrator's `auth.redirect_uris`. */
export const SIGN_IN_PATH = "/sign-in";
const PENDING_KEY = "micold.signin";
/** What a session restored from the cookie is called: the cookie does not say. */
const RESTORED_NAME = "Signed in";

/** What `createHttpAuth` needs from the page beyond the token calls; tests pass their own. */
export interface HttpAuthEnv extends AuthEnv {
  /** Leaves the page for `url`. */
  navigate(url: string): void;
  /** This tab's session storage. */
  store: { get(key: string): string | null; set(key: string, value: string): void; remove(key: string): void };
  randomBytes(count: number): Uint8Array;
  /** SHA-256 of the ASCII `text`. */
  sha256(text: string): Promise<Uint8Array>;
}

export function browserHttpEnv(): HttpAuthEnv {
  return {
    ...browserEnv(),
    navigate: (url) => window.location.assign(url),
    store: {
      get: (key) => window.sessionStorage.getItem(key),
      set: (key, value) => window.sessionStorage.setItem(key, value),
      remove: (key) => window.sessionStorage.removeItem(key),
    },
    randomBytes: (count) => crypto.getRandomValues(new Uint8Array(count)),
    sha256: async (text) => new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text))),
  };
}

export interface HttpAuthOptions extends Omit<TokenSessionOptions, "env"> {
  env?: HttpAuthEnv;
}

/** What survives the trip to the provider. */
interface Pending {
  verifier: string;
  providerId: string;
  providerName: string;
  returnTo?: string;
  /** The invite presented, if any: a refusal then reads differently, and a retry presents it again. */
  invite?: string;
}

function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes)).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function readPending(env: HttpAuthEnv): Pending | undefined {
  const text = env.store.get(PENDING_KEY);
  env.store.remove(PENDING_KEY);
  if (text === null) return undefined;
  try {
    const value = JSON.parse(text) as Partial<Pending>;
    return typeof value.verifier === "string" && typeof value.providerId === "string"
      ? { verifier: value.verifier, providerId: value.providerId, providerName: value.providerName ?? value.providerId, returnTo: value.returnTo, invite: value.invite }
      : undefined;
  } catch {
    return undefined;
  }
}

/** The status a call ended with, or `unavailable`. */
function statusOf(answer: Answer): number | "unavailable" | "issued" {
  if (answer === "unavailable") return "unavailable";
  return "issued" in answer ? "issued" : answer.status;
}

/** The auth service with the two operations only the real one has. */
export type HttpAuthService = AuthService & Required<Pick<AuthService, "completeSignIn" | "restoreSession">>;

export function createHttpAuth(options: HttpAuthOptions): HttpAuthService {
  const env = options.env ?? browserHttpEnv();
  const tokens = createTokenSession({ ...options, env });
  const names = new Map<string, string>();

  /** The query of the page URL, or none outside a page. */
  const pageParams = (): URL | undefined => {
    const href = env.pageUrl();
    return href === undefined ? undefined : new URL(href);
  };
  const returning = (url: URL | undefined): boolean => !!url && (url.searchParams.has(CODE_PARAM) || url.searchParams.has(ERROR_PARAM));

  async function start(providerId: string, signInOptions: SignInOptions): Promise<AuthSession | AuthFailure> {
    const page = pageParams();
    if (!page) return { failure: "failed" };
    const verifier = base64url(env.randomBytes(32));
    let challenge: string;
    try {
      challenge = base64url(await env.sha256(verifier));
    } catch {
      return { failure: "failed" }; // no WebCrypto: not a secure context
    }
    const { answer, json } = await tokens.call("POST", "/auth/start", {
      provider: providerId,
      redirect_uri: new URL(SIGN_IN_PATH, page).toString(),
      code_challenge: challenge,
      ...(signInOptions.invite ? { invite: signInOptions.invite } : {}),
    });
    const status = statusOf(answer);
    const url = (json as { authorize_url?: unknown } | undefined)?.authorize_url;
    if (status === 200 && typeof url === "string") {
      const pending: Pending = { verifier, providerId, providerName: names.get(providerId) ?? providerId, returnTo: signInOptions.returnTo, invite: signInOptions.invite };
      env.store.set(PENDING_KEY, JSON.stringify(pending));
      env.navigate(url);
      return new Promise(() => undefined); // the page is going away
    }
    if (status === 429) return { failure: "rateLimited" };
    return { failure: status === 401 ? "refused" : "failed" };
  }

  return {
    async listProviders() {
      const { answer, json } = await tokens.call("GET", "/auth/providers");
      if (statusOf(answer) !== 200 || !Array.isArray(json)) throw new Error("the sign-in options could not be loaded");
      const listed = (json as { id: string; name: string }[]).map((p) => ({ id: p.id, name: p.name, configured: true }));
      for (const p of listed) names.set(p.id, p.name);
      return listed.length > 0 ? listed : [{ id: LOCAL_PROVIDER_ID, name: "Local orchestrator", configured: true }];
    },
    signIn: (providerId, signInOptions = {}) => (providerId === LOCAL_PROVIDER_ID ? signInLocal(tokens, env) : start(providerId, signInOptions)),
    async completeSignIn(): Promise<SignInReturn | AuthFailure | null> {
      const url = pageParams();
      if (!url || !returning(url)) return null;
      const code = url.searchParams.get(CODE_PARAM);
      const error = url.searchParams.get(ERROR_PARAM);
      url.searchParams.delete(CODE_PARAM);
      url.searchParams.delete(ERROR_PARAM);
      env.replaceUrl(url.pathname + url.search + url.hash);
      const pending = readPending(env);
      const who = pending
        ? { providerId: pending.providerId, providerName: pending.providerName, resume: { invite: pending.invite, returnTo: pending.returnTo } }
        : {};
      if (code === null || code === "") {
        if (error === "cancelled") return { failure: "cancelled", ...who };
        if (error === "refused") return { failure: pending?.invite ? "invalidInvite" : "uninvited", ...who };
        return { failure: "failed", ...who };
      }
      if (!pending) return { failure: "expired" }; // a reload of a return already used
      const { answer } = await tokens.call("POST", "/auth/token", { auth_code: code, code_verifier: pending.verifier });
      if (typeof answer === "object" && "issued" in answer) return { session: tokens.adopt(answer.issued, pending.providerName), returnTo: pending.returnTo };
      const status = statusOf(answer);
      return { failure: status === 401 ? "expired" : status === 429 ? "rateLimited" : "failed", ...who };
    },
    async restoreSession() {
      if (returning(pageParams())) return null;
      const answer = await tokens.post("/auth/refresh");
      return typeof answer === "object" && "issued" in answer ? tokens.adopt(answer.issued, RESTORED_NAME) : null;
    },
    currentSession: tokens.currentSession,
    signOut: tokens.signOut,
    onSessionLost: tokens.onSessionLost,
  };
}
