// Content that is costly to mount and can wait until it is near the screen (#2370, #2557): until then
// `placeholder` stands in its place, a cheap plain-text copy, so nothing is missing from the page.
// Once shown in full it stays so. The full content is rarely as tall as the placeholder, so a part
// mounted above the view moves the scroll position by the difference: what is being read stays put,
// also where the browser does not anchor it itself (Safari). Without IntersectionObserver there is nothing to wait for, and the
// full content is mounted at once.
import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { View } from "react-native";

/** How far from the screen content is mounted ahead of being scrolled to. */
const AHEAD = "1000px";

/** The vertically scrolling element `element` is in; none outside a browser. */
function scrollerOf(element: HTMLElement): HTMLElement | null {
  for (let at = element.parentElement; at; at = at.parentElement) {
    if (at.scrollHeight > at.clientHeight && /auto|scroll/.test(getComputedStyle(at).overflowY)) return at;
  }
  return null;
}

/** `eager`: mounted in full at once. `children` is called only when it is. */
export function Deferred({ eager = false, placeholder, children }: { eager?: boolean; placeholder: React.ReactNode; children: () => React.ReactNode }) {
  const [near, setNear] = useState(() => typeof IntersectionObserver === "undefined");
  const ref = useRef<React.ComponentRef<typeof View>>(null);
  const full = eager || near;
  // Where the part ended before it was mounted, if it began above the view.
  const held = useRef<{ scroller: HTMLElement; bottom: number } | null>(null);
  useLayoutEffect(() => {
    const was = held.current;
    if (!full || !was) return;
    held.current = null;
    was.scroller.scrollTop += (ref.current as unknown as HTMLElement).getBoundingClientRect().bottom - was.bottom;
  }, [full]);
  useEffect(() => {
    // `eager` content that stops being so stays mounted.
    if (eager) setNear(true);
    if (full) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        const element = ref.current as unknown as HTMLElement;
        const scroller = scrollerOf(element);
        if (scroller) {
          // Ours alone: with the browser's anchoring too, the difference could be applied twice.
          scroller.style.overflowAnchor = "none";
          const box = element.getBoundingClientRect();
          if (box.top < scroller.getBoundingClientRect().top) held.current = { scroller, bottom: box.bottom };
        }
        setNear(true);
      },
      // `scrollMargin` reaches into the page's own scroller, where the browser knows it.
      { rootMargin: AHEAD, scrollMargin: AHEAD } as IntersectionObserverInit,
    );
    observer.observe(ref.current as unknown as Element);
    return () => observer.disconnect();
  }, [eager, full]);
  return <View ref={ref}>{full ? children() : placeholder}</View>;
}
