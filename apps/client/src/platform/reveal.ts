// Scrolls one list so that an element of it is in its window (2310, #3030).

type Box = { top: number; bottom: number; left?: number; right?: number };
export type Measurable = {
  getBoundingClientRect?: () => Box;
  parentElement?: Measurable | null;
  scrollTop?: number;
  scrollLeft?: number;
  clientHeight?: number;
  clientWidth?: number;
  scrollHeight?: number;
  scrollWidth?: number;
  tagName?: string;
  overflowX?: string;
  overflowY?: string;
};
/** `block`: a row in a list that scrolls down. `inline`: a tab in a row that scrolls sideways (#3109). */
export type RevealAxis = "block" | "inline";

/** What each axis reads and moves. An offset grows with its end edge in either reading direction. */
const AXES = {
  block: { start: "top", end: "bottom", offset: "scrollTop", client: "clientHeight", content: "scrollHeight", overflow: "overflowY" },
  inline: { start: "left", end: "right", offset: "scrollLeft", client: "clientWidth", content: "scrollWidth", overflow: "overflowX" },
} as const;

const SCROLLING = ["auto", "scroll"];

/** A list that scrolls on its own along `axis`: overflowing and styled to scroll, and never the page (`html`, `body`). */
function isScrollList(el: Measurable, axis: RevealAxis): boolean {
  const { client, content, overflow } = AXES[axis];
  if (el.tagName === "BODY" || el.tagName === "HTML") return false;
  if ((el[content] ?? 0) <= (el[client] ?? 0)) return false;
  return SCROLLING.includes(typeof Element !== "undefined" && el instanceof Element ? getComputedStyle(el)[overflow] : (el[overflow] ?? "auto"));
}

/**
 * Scrolls the list a row is in so the row is inside its window, where the platform can (the web); elsewhere
 * nothing happens. Whole pixels: a browser rounds a scroll offset, which could leave the row's edge out.
 * Only that list moves: `scrollIntoView` would scroll the page behind the dialog too.
 */
export function reveal(el: Measurable | null, axis: RevealAxis = "block"): void {
  const { start, end, offset } = AXES[axis];
  let list = el?.parentElement;
  while (list && !isScrollList(list, axis)) list = list.parentElement;
  const row = el?.getBoundingClientRect?.();
  const port = list?.getBoundingClientRect?.();
  if (!list || !row || !port) return;
  const before = (row[start] ?? 0) - (port[start] ?? 0);
  const after = (row[end] ?? 0) - (port[end] ?? 0);
  if (before < 0) list[offset] = (list[offset] ?? 0) + Math.floor(before);
  else if (after > 0) list[offset] = (list[offset] ?? 0) + Math.ceil(after);
}
