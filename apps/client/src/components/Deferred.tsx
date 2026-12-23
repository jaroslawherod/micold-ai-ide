// Content that is costly to mount and can wait until it is near the screen (#2370, #2557): until then
// `placeholder` stands in its place, a cheap plain-text copy, so nothing is missing from the page.
// Once shown in full it stays so. Without IntersectionObserver there is nothing to wait for, and the
// full content is mounted at once.
import React, { useEffect, useRef, useState } from "react";
import { View } from "react-native";

/** How far from the screen content is mounted ahead of being scrolled to. */
const AHEAD = "1000px";

/** `eager`: mounted in full at once. `children` is called only when it is. */
export function Deferred({ eager = false, placeholder, children }: { eager?: boolean; placeholder: React.ReactNode; children: () => React.ReactNode }) {
  const [near, setNear] = useState(() => typeof IntersectionObserver === "undefined");
  const ref = useRef<React.ComponentRef<typeof View>>(null);
  const full = eager || near;
  useEffect(() => {
    // `eager` content that stops being so stays mounted.
    if (eager) setNear(true);
    if (full) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) setNear(true);
      },
      // `scrollMargin` reaches into the page's own scroller, where the browser knows it.
      { rootMargin: AHEAD, scrollMargin: AHEAD } as IntersectionObserverInit,
    );
    observer.observe(ref.current as unknown as Element);
    return () => observer.disconnect();
  }, [eager, full]);
  return <View ref={ref}>{full ? children() : placeholder}</View>;
}
