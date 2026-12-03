// Keys the navigation takes (#2061 T089), shared with the terminal, which leaves them to the page.

/** Alt+ArrowDown / Alt+ArrowUp with no other modifier (#2061 T089). */
export function isSessionStepKey(e: KeyboardEvent): boolean {
  return e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && (e.key === "ArrowDown" || e.key === "ArrowUp");
}
