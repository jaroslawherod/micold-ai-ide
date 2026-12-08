// Sign-in for an orchestrator on this machine (#1733 M1, FR-015): there is no provider, so the one
// "local" provider redeems the one-time local access link the orchestrator's operator created
// (`micold-daemon orchestrator auth local-link`). The link token arrives in the page URL
// (`?link=<token>`); it is redeemed at `/auth/local` with `credentials: include`, which sets the
// refresh cookie and returns the access token, and the parameter is then removed from the URL. The
// token handling (memory only, renewal at 80% of its life) is `tokenSession.ts`; #1733 M3's
// `httpAuth.ts` adds the provider sign-in and keeps this one for a deployment with no provider.
import type { AuthFailure, AuthService, AuthSession } from "../api";
import { browserEnv, createTokenSession, type AuthEnv, type TokenSession, type TokenSessionOptions } from "./tokenSession";

export const LOCAL_PROVIDER_ID = "local";
/** The query parameter that carries the local access link. */
export const LINK_PARAM = "link";
/** What the local sign-in names the person. */
const LOCAL_NAME = "Local";

/** What `createLocalAuth` needs from the page; tests pass their own. */
export type LocalAuthEnv = AuthEnv;

export interface LocalAuthOptions extends Omit<TokenSessionOptions, "env"> {
  env?: LocalAuthEnv;
}

/** The page URL without the link parameter, or `undefined` when it has none. */
function withoutLink(href: string): { token: string; url: string } | undefined {
  const url = new URL(href);
  const token = url.searchParams.get(LINK_PARAM);
  if (!token) return undefined;
  url.searchParams.delete(LINK_PARAM);
  return { token, url: url.pathname + url.search + url.hash };
}

/** The local sign-in on `tokens`: redeem the link in the page URL, else try the refresh cookie of an earlier sign-in. */
export async function signInLocal(tokens: TokenSession, env: AuthEnv): Promise<AuthSession | AuthFailure> {
  const href = env.pageUrl();
  const link = href === undefined ? undefined : withoutLink(href);
  if (link) env.replaceUrl(link.url); // A link is single use: drop it from the URL whatever the answer.
  const answer = link ? await tokens.post("/auth/local", { token: link.token }) : await tokens.post("/auth/refresh");
  if (typeof answer === "object" && "issued" in answer) return tokens.adopt(answer.issued, LOCAL_NAME);
  // Say which way it went wrong (#2270): only a 401 is a verdict on the link (none to redeem, or one the
  // orchestrator would not take); no answer, a server error or an Origin refusal is a failed sign-in.
  if (typeof answer === "object" && answer.status === 401) return { failure: link ? "linkUsed" : "noLink" };
  if (typeof answer === "object" && answer.status === 429) return { failure: "rateLimited" };
  return { failure: "failed" };
}

export function createLocalAuth(options: LocalAuthOptions): AuthService {
  const env = options.env ?? browserEnv();
  const tokens = createTokenSession({ ...options, env });
  return {
    listProviders: async () => [{ id: LOCAL_PROVIDER_ID, name: "Local orchestrator", configured: true }],
    signIn: async (providerId) => (providerId === LOCAL_PROVIDER_ID ? signInLocal(tokens, env) : { failure: "refused" }),
    currentSession: tokens.currentSession,
    signOut: tokens.signOut,
    onSessionLost: tokens.onSessionLost,
  };
}
