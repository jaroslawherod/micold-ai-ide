// Sign-in for an orchestrator on this machine (#1733 M1, FR-015): there is no provider, so the one
// "local" provider redeems the one-time local access link the orchestrator's operator created
// (`micold-daemon orchestrator auth local-link`). The link token arrives in the page URL
// (`?link=<token>`); it is redeemed at `/auth/local` with `credentials: include`, which sets the
// refresh cookie and returns the access token, and the parameter is then removed from the URL. The
// access token lives only in the session object (memory), never in storage or a URL (FR-007). A
// timer renews it through `/auth/refresh` at 80% of its life. #1951 prints the link; #1733 M3
// replaces this with the provider sign-in.
import { createAuthSession, type AuthService, type AuthSession, type Unsubscribe } from "../api";

export const LOCAL_PROVIDER_ID = "local";
/** The query parameter that carries the local access link. */
export const LINK_PARAM = "link";

/** What `createLocalAuth` needs from the page; tests pass their own. */
export interface LocalAuthEnv {
  fetch: (url: string, init: { method: string; credentials: "include"; headers?: Record<string, string>; body?: string }) => Promise<{
    ok: boolean;
    json(): Promise<unknown>;
  }>;
  /** The page's current URL, or none outside a page. */
  pageUrl(): string | undefined;
  /** Replaces the page's URL without a navigation. */
  replaceUrl(url: string): void;
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

function browserEnv(): LocalAuthEnv {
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

export interface LocalAuthOptions {
  /** The orchestrator's HTTP origin, like `http://127.0.0.1:8730`. */
  apiBase: string;
  /** Called with each new session, so the socket can open or use the refreshed token. */
  onSession?: (session: AuthSession) => void;
  env?: LocalAuthEnv;
}

interface Issued {
  access_token: string;
  expires_in: number;
}

function isIssued(value: unknown): value is Issued {
  const v = value as Partial<Issued> | null;
  return typeof v?.access_token === "string" && typeof v.expires_in === "number";
}

/** The page URL without the link parameter, or `undefined` when it has none. */
function withoutLink(href: string): { token: string; url: string } | undefined {
  const url = new URL(href);
  const token = url.searchParams.get(LINK_PARAM);
  if (!token) return undefined;
  url.searchParams.delete(LINK_PARAM);
  return { token, url: url.pathname + url.search + url.hash };
}

export function createLocalAuth(options: LocalAuthOptions): AuthService {
  const env = options.env ?? browserEnv();
  let session: AuthSession | null = null;
  let timer: unknown;
  const lost = new Set<() => void>();

  const adopt = (issued: Issued): AuthSession => {
    session = createAuthSession(issued.access_token, { name: "Local" });
    if (timer !== undefined) env.clearTimeout(timer);
    // Renew at 80% of the token's life (FR-006).
    timer = env.setTimeout(() => void refresh(), Math.max(1, issued.expires_in * 800));
    options.onSession?.(session);
    return session;
  };

  const loseSession = (): void => {
    session = null;
    for (const cb of [...lost]) cb();
  };

  const post = async (path: string, body?: unknown): Promise<Issued | null> => {
    try {
      const reply = await env.fetch(`${options.apiBase}${path}`, {
        method: "POST",
        credentials: "include",
        ...(body === undefined ? {} : { headers: { "content-type": "application/json" }, body: JSON.stringify(body) }),
      });
      if (!reply.ok) return null;
      const json = await reply.json();
      return isIssued(json) ? json : null;
    } catch {
      return null;
    }
  };

  async function refresh(): Promise<void> {
    const issued = await post("/auth/refresh");
    if (issued) adopt(issued);
    else loseSession();
  }

  return {
    listProviders: async () => [{ id: LOCAL_PROVIDER_ID, name: "Local orchestrator", configured: true }],
    async signIn(providerId) {
      if (providerId !== LOCAL_PROVIDER_ID) return { failure: "refused" };
      const href = env.pageUrl();
      const link = href === undefined ? undefined : withoutLink(href);
      if (link) {
        // A link is single use: drop it from the URL whatever the answer.
        env.replaceUrl(link.url);
        const issued = await post("/auth/local", { token: link.token });
        return issued ? adopt(issued) : { failure: "refused" };
      }
      // No link: the refresh cookie of an earlier sign-in may still be good.
      const issued = await post("/auth/refresh");
      return issued ? adopt(issued) : { failure: "refused" };
    },
    currentSession: () => session,
    signOut: async () => {
      if (timer !== undefined) env.clearTimeout(timer);
      timer = undefined;
      session = null;
      await post("/auth/logout");
    },
    onSessionLost: (cb): Unsubscribe => {
      lost.add(cb);
      return () => lost.delete(cb);
    },
  };
}
