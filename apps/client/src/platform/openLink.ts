// A link clicked in terminal output (#2061 M5g2, T152): opened in a new tab that gets no
// `window.opener` and no referrer, so the page opened cannot reach back into the client.
// Only http and https open; the web-links addon matches nothing else, and this holds if that changes.
export function openLink(_event: MouseEvent, uri: string): void {
  if (!/^https?:\/\//i.test(uri)) return;
  window.open(uri, "_blank", "noopener,noreferrer");
}
