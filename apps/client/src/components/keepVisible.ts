// Keeps the highlighted or selected row of a scrolling list inside the list's window (2310 FR-007,
// #2351): shared by the New session Picker's rows and the composer's slash-command menu.
import { useEffect, useRef } from "react";

type Box = { top: number; bottom: number };
export type Measurable = { getBoundingClientRect?: () => Box; parentElement?: Measurable | null; scrollTop?: number; clientHeight?: number; scrollHeight?: number; tagName?: string; overflowY?: string };

const SCROLLING = ["auto", "scroll"];

/** A list that scrolls on its own: overflowing and styled to scroll, and never the page (`html`, `body`). */
function isScrollList(el: Measurable): boolean {
  if (el.tagName === "BODY" || el.tagName === "HTML") return false;
  if ((el.scrollHeight ?? 0) <= (el.clientHeight ?? 0)) return false;
  const overflowY = typeof Element !== "undefined" && el instanceof Element ? getComputedStyle(el).overflowY : (el.overflowY ?? "auto");
  return SCROLLING.includes(overflowY);
}

/**
 * Scrolls the list a row is in so the row is inside its window, where the platform can (the web); elsewhere
 * nothing happens. Only that list moves: `scrollIntoView` would scroll the page behind the dialog too.
 */
export function reveal(el: Measurable | null): void {
  let list = el?.parentElement;
  while (list && !isScrollList(list)) list = list.parentElement;
  const row = el?.getBoundingClientRect?.();
  const port = list?.getBoundingClientRect?.();
  if (!list || !row || !port) return;
  const above = row.top - port.top;
  const below = row.bottom - port.bottom;
  if (above < 0) list.scrollTop = (list.scrollTop ?? 0) + above;
  else if (below > 0) list.scrollTop = (list.scrollTop ?? 0) + below;
}

/** A ref for a row that `reveal`s it whenever it becomes `shown` (an arrow key moved onto it). */
export function useKeepVisible(shown: boolean): React.MutableRefObject<Measurable | null> {
  const ref = useRef<Measurable | null>(null);
  useEffect(() => {
    if (shown) reveal(ref.current);
  }, [shown]);
  return ref;
}
