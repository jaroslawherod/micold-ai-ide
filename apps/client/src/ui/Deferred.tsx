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

/** Each scroller whose anchoring is off for parts about to be mounted: how many, and what it was. */
const unanchored = new WeakMap<HTMLElement, { parts: number; was: string }>();

/** Turns the browser's anchoring of `scroller` off; the returned call gives it back. Parts mounted in
 *  one commit share it, and only the last gives it back. */
function unanchor(scroller: HTMLElement): () => void {
  const entry = unanchored.get(scroller) ?? { parts: 0, was: scroller.style.overflowAnchor };
  unanchored.set(scroller, entry);
  entry.parts++;
  scroller.style.overflowAnchor = "none";
  return () => {
    if (--entry.parts > 0) return;
    scroller.style.overflowAnchor = entry.was;
    unanchored.delete(scroller);
  };
}

/** `eager`: mounted in full at once. `children` is called only when it is. */
export function Deferred({ eager = false, placeholder, children }: { eager?: boolean; placeholder: React.ReactNode; children: () => React.ReactNode }) {
  const [near, setNear] = useState(() => typeof IntersectionObserver === "undefined");
  const ref = useRef<React.ComponentRef<typeof View>>(null);
  const full = eager || near;
  // Where the part ended before it was mounted, if it began above the view.
  const held = useRef<{ scroller: HTMLElement; bottom: number; release: () => void } | null>(null);
  useLayoutEffect(() => {
    const was = held.current;
    if (!full || !was) return;
    held.current = null;
    was.scroller.scrollTop += (ref.current as unknown as HTMLElement).getBoundingClientRect().bottom - was.bottom;
    was.release();
  }, [full]);
  // Gone before it was mounted.
  useLayoutEffect(() => () => held.current?.release(), []);
  useEffect(() => {
    // `eager` content that stops being so stays mounted.
    if (eager) setNear(true);
    if (full) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (!entries.some((e) => e.isIntersecting)) return;
        const element = ref.current as unknown as HTMLElement;
        const scroller = scrollerOf(element);
        if (scroller && !held.current) {
          const box = element.getBoundingClientRect();
          // Ours alone for this commit: with the browser's anchoring too, the difference could be applied twice.
          if (box.top < scroller.getBoundingClientRect().top) held.current = { scroller, bottom: box.bottom, release: unanchor(scroller) };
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
