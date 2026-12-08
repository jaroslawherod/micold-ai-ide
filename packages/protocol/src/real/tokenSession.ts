// The token half of the client's sign-in, shared by the local access link and the provider sign-in
// (#1733 M1, M3): the access token lives in memory only (FR-007), a timer renews it through
// `/auth/refresh` at 80% of its life (FR-006, FR-022), and the refresh cookie rides on every call
// (`credentials: include`). The two sign-ins differ in how they first get a token, nothing else.
import { createAuthSession, type AuthSession, type Unsubscribe } from "../api";

/** Tries of a token renewal that gets no answer, and the wait between them. */
const RENEW_ATTEMPTS = 3;
const RENEW_RETRY_MS = 5_000;

/** What the sign-ins need from the page; tests pass their own. */
export interface AuthEnv {
  fetch: (url: string, init: { method: string; credentials: "include"; headers?: Record<string, string>; body?: string }) => Promise<{
    ok: boolean;
    status?: number;
    json(): Promise<unknown>;
  }>;
  /** The page's current URL, or none outside a page. */
  pageUrl(): string | undefined;
  /** Replaces the page's URL without a navigation. */
  replaceUrl(url: string): void;
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

export function browserEnv(): AuthEnv {
  return {
    fetch: (url, init) => fetch(url, init),
    pageUrl: () => (typeof window === "undefined" ? undefined : window.location.href),
    replaceUrl: (url) => {
      if (typeof window !== "undefined") window.history.replaceState(window.history.state, "", url);
    },
    setTimeout: (fn, ms) => setTimeout(fn, ms),
    clearTimeout: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
  };
}

export interface TokenSessionOptions {
  /** The orchestrator's HTTP origin, like `http://127.0.0.1:8730`. */
  apiBase: string;
  /** Called with each new session, so the socket can open or use the refreshed token. */
  onSession?: (session: AuthSession) => void;
  /** Called after `signOut`, so the socket closes. */
  onSignedOut?: () => void;
  env: AuthEnv;
}

export interface Issued {
  access_token: string;
  expires_in: number;
}

export function isIssued(value: unknown): value is Issued {
  const v = value as Partial<Issued> | null;
  return typeof v?.access_token === "string" && typeof v.expires_in === "number";
}

/** What a call to the orchestrator came to: the issued token, a refusal (`status` says which), or no answer worth trusting. */
export type Answer = { issued: Issued } | { status: number } | "unavailable";

export function createTokenSession(options: TokenSessionOptions) {
  const { env } = options;
  let session: AuthSession | null = null;
  let timer: unknown;
  const lost = new Set<() => void>();

  const adopt = (issued: Issued, name: string): AuthSession => {
    session = createAuthSession(issued.access_token, { name });
    if (timer !== undefined) env.clearTimeout(timer);
    // Renew at 80% of the token's life (FR-006).
    timer = env.setTimeout(() => void refresh(name), Math.max(1, issued.expires_in * 800));
    options.onSession?.(session);
    return session;
  };

  const loseSession = (): void => {
    session = null;
    for (const cb of [...lost]) cb();
  };

  /** A request to `path`; `answer.issued` when it handed out a token, else why not. A 5xx or no answer is `unavailable`: worth retrying. */
  const call = async (method: "GET" | "POST", path: string, body?: unknown): Promise<{ answer: Answer; json?: unknown }> => {
    try {
      const reply = await env.fetch(`${options.apiBase}${path}`, {
        method,
        credentials: "include",
        ...(body === undefined ? {} : { headers: { "content-type": "application/json" }, body: JSON.stringify(body) }),
      });
      const status = reply.status ?? 0;
      if (!reply.ok) return { answer: status >= 500 ? "unavailable" : { status } };
      const json = await reply.json().catch(() => undefined);
      return { answer: isIssued(json) ? { issued: json } : { status }, json };
    } catch {
      return { answer: "unavailable" };
    }
  };
  const post = async (path: string, body?: unknown): Promise<Answer> => (await call("POST", path, body)).answer;

  // A renewal that gets no answer (a network blip, the store briefly down) is tried again; only the
  // server's refusal, or the retries running out, ends the session.
  async function refresh(name: string, attempt = 1): Promise<void> {
    const answer = await post("/auth/refresh");
    if (typeof answer === "object" && "issued" in answer) {
      adopt(answer.issued, name);
    } else if (answer === "unavailable" && attempt < RENEW_ATTEMPTS) {
      timer = env.setTimeout(() => void refresh(name, attempt + 1), RENEW_RETRY_MS);
    } else {
      loseSession();
    }
  }

  return {
    adopt,
    call,
    post,
    currentSession: () => session,
    async signOut(): Promise<void> {
      if (timer !== undefined) env.clearTimeout(timer);
      timer = undefined;
      session = null;
      options.onSignedOut?.();
      await post("/auth/logout");
    },
    onSessionLost(cb: () => void): Unsubscribe {
      lost.add(cb);
      return () => lost.delete(cb);
    },
  };
}

export type TokenSession = ReturnType<typeof createTokenSession>;
