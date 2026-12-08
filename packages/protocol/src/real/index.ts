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

/** The real `Api` for the orchestrator at `url`; it connects at once so the banner tells the truth. */
export function createRealApi(url: string = DEFAULT_ORCHESTRATOR_URL): Api {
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
