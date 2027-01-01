// Bringing an element of the page into view by its test id, on the web; nowhere else is there a page to ask.
type Element = { scrollIntoView?(options: object): void; focus?(options: object): void };
type Page = { querySelector(selector: string): Element | null };

/** The DOM's own, which React Native's types do not name. */
const find = (testID: string) => (globalThis as unknown as { document?: Page }).document?.querySelector(`[data-testid="${testID}"]`);

export const scrollToTestID = (testID: string, block: "start" | "center" = "center") => find(testID)?.scrollIntoView?.({ block });
export const focusTestID = (testID: string) => find(testID)?.focus?.({ preventScroll: true });
