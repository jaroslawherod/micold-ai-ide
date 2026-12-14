// Opening a link from untrusted text in a new tab that gets no `window.opener` and no referrer, so
// the page opened cannot reach back into the client (#2061 M5g2 T152, #2377 FR-005).
import { safeLinkTarget } from "../components/markdown/linkPolicy";

/** Opens an http, https or mailto URI in a new context with no opener and no referrer; ignores anything else. */
export function openExternalLink(uri: string): void {
  const target = safeLinkTarget(uri);
  if (target === null) return;
  window.open(target, "_blank", "noopener,noreferrer");
}

/** A link clicked in terminal output. Only http and https open; the web-links addon matches nothing
 * else, and this holds if that changes. */
export function openLink(_event: MouseEvent, uri: string): void {
  if (!/^https?:\/\//i.test(uri)) return;
  openExternalLink(uri);
}
