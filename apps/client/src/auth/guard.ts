// Route guard (FR-007, FR-008): every route but sign-in needs a session; the asked-for route rides
// along as `returnTo` and is honoured only when it is a same-origin app path.
import { LINK_PARAM } from "@micold/protocol/real";

export const SIGN_IN_PATH = "/sign-in";

const BASE = "http://micold.invalid";

/** Whether `pathname` is the sign-in page, ignoring case, percent-escapes and a trailing slash. */
export function isSignInPath(pathname: string): boolean {
  let decoded: string;
  try {
    decoded = decodeURIComponent(pathname);
  } catch {
    return false;
  }
  return (decoded.replace(/\/+$/, "") || "/").toLowerCase() === SIGN_IN_PATH;
}

/** Where to send a visitor, or `null` to let the route render; sign-in is always its canonical path. */
export function guardRedirect(pathname: string, signedIn: boolean, search = ""): string | null {
  // The router matches case and escapes exactly: send any other spelling to the one it serves.
  if (isSignInPath(pathname)) return pathname === SIGN_IN_PATH ? null : SIGN_IN_PATH;
  if (signedIn) return null;
  // The query rides along too, so a copied `/?session=<id>` opens that session after sign-in (#2061 T087).
  // A local access link (`?link=`) is redeemed on the sign-in page, so it moves there as a parameter of
  // its own and stays out of `returnTo`: inside it nothing would redeem it, and it would outlive its use.
  const params = new URLSearchParams(search);
  const link = params.get(LINK_PARAM);
  params.delete(LINK_PARAM);
  const rest = params.toString();
  const route = `${pathname}${rest ? `?${rest}` : ""}`;
  const query = [route === "/" ? "" : `returnTo=${encodeURIComponent(route)}`, link ? `${LINK_PARAM}=${encodeURIComponent(link)}` : ""].filter(Boolean).join("&");
  return query ? `${SIGN_IN_PATH}?${query}` : SIGN_IN_PATH;
}

/** The route to open after sign-in (path, query and fragment) if it is safe, else home. */
export function returnTarget(returnTo: string | string[] | undefined): string {
  const raw = Array.isArray(returnTo) ? returnTo[0] : returnTo;
  // eslint-disable-next-line no-control-regex
  if (!raw || !raw.startsWith("/") || /[\u0000-\u001f\u007f\\]/.test(raw)) return "/";
  let url: URL;
  try {
    url = new URL(raw, BASE);
  } catch {
    return "/";
  }
  if (url.origin !== BASE || raw.startsWith("//")) return "/";
  if (isSignInPath(url.pathname) || /^\/%2f/i.test(url.pathname)) return "/";
  return `${url.pathname}${url.search}${url.hash}`;
}
