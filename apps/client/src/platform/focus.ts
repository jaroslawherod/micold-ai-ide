// Whether this browser window has the user's focus (#2061 M5g1): the page is visible and its window
// (or a frame in it) has keyboard focus. Guarded: without a document the window counts as focused.

/** Whether the page is visible and its window has focus. */
export const windowFocused = (): boolean => typeof document === "undefined" || (document.visibilityState !== "hidden" && document.hasFocus());

/** Calls `cb` when focus or visibility may have changed; returns the unsubscribe. */
export function onWindowFocusChange(cb: () => void): () => void {
  if (typeof window === "undefined" || typeof document === "undefined") return () => {};
  window.addEventListener("focus", cb);
  window.addEventListener("blur", cb);
  document.addEventListener("visibilitychange", cb);
  return () => {
    window.removeEventListener("focus", cb);
    window.removeEventListener("blur", cb);
    document.removeEventListener("visibilitychange", cb);
  };
}
