export { BrowserTransport, POLICY_CLOSE, type BrowserEnv, type SocketLike } from "./BrowserTransport";
export { REAL_DEFAULTS, RealOrchestratorApi, type RealOptions } from "./RealOrchestratorApi";

/** The orchestrator address when `EXPO_PUBLIC_ORCHESTRATOR_URL` is unset: the local stack's (FR-016). */
export const DEFAULT_ORCHESTRATOR_URL = "ws://127.0.0.1:8730/api/ws";
export { createLocalAuth, LINK_PARAM, LOCAL_PROVIDER_ID, type LocalAuthEnv, type LocalAuthOptions } from "./localAuth";
export { createHttpAuth, SIGN_IN_PATH, type HttpAuthEnv, type HttpAuthOptions } from "./httpAuth";

import type { Api, AuthService } from "../api";
import { BrowserTransport } from "./BrowserTransport";
import { createHttpAuth } from "./httpAuth";
import { RealOrchestratorApi } from "./RealOrchestratorApi";

/**
 * The orchestrator's socket address: `configured` (`EXPO_PUBLIC_ORCHESTRATOR_URL`) when set, else the
 * page's own origin (local mode serves the client from the API's origin, #1951 R5), else the local
 * stack's default for a page that is not served over http(s).
 */
export function orchestratorUrl(
  configured: string | undefined,
  page: { protocol: string; host: string } | undefined = typeof window === "undefined" ? undefined : window.location,
): string {
  if (configured) return configured;
  if (page?.protocol === "http:" || page?.protocol === "https:") {
    return `${page.protocol === "https:" ? "wss" : "ws"}://${page.host}/api/ws`;
  }
  return DEFAULT_ORCHESTRATOR_URL;
}

/** The real `Api` for the orchestrator at `url`; it connects at once so the banner tells the truth. */
export function createRealApi(url: string = orchestratorUrl(undefined)): Api {
  let auth: AuthService | undefined;
  const orchestrator = new RealOrchestratorApi(
    new BrowserTransport(url),
    {
      now: () => Date.now(),
      setTimeout: (fn, ms) => setTimeout(fn, ms),
      clear: (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
    },
    { accessToken: () => auth?.currentSession()?.accessToken },
  );
  auth = createHttpAuth({
    apiBase: httpBase(url),
    onSession: () => orchestrator.authenticated(),
    onSignedOut: () => orchestrator.deauthenticated(),
  });
  auth.onSessionLost(() => orchestrator.deauthenticated());
  // The socket opens once the sign-in has a token to send first (FR-002).
  orchestrator.start();
  return { orchestrator, auth };
}

/** The HTTP origin of the orchestrator whose socket is at `url`: `ws://h:p/api/ws` is `http://h:p`. */
export function httpBase(url: string): string {
  return url.replace(/^ws/, "http").replace(/\/api\/ws.*$/, "");
}
