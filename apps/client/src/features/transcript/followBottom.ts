// Keeps a scroll view on its newest content (2174 FR-027, Review A M1b F2): it starts at the bottom,
// stays there while content grows, and stops following once the user scrolls up to read; scrolling
// back to the bottom, or `follow()` (a send), follows again.
import { useCallback, useRef, useState } from "react";
import type { NativeScrollEvent, NativeSyntheticEvent } from "react-native";

/** How close to the end still counts as at the bottom, in px. */
export const FOLLOW_SLACK = 48;

/** Whether a scroll position is at the bottom of its content, within `FOLLOW_SLACK`. */
export function atBottom({ contentOffset, contentSize, layoutMeasurement }: Pick<NativeScrollEvent, "contentOffset" | "contentSize" | "layoutMeasurement">): boolean {
  return contentSize.height - contentOffset.y - layoutMeasurement.height <= FOLLOW_SLACK;
}

export interface Scrollable {
  scrollToEnd(options?: { animated?: boolean }): void;
}

export function useFollowBottom<T extends Scrollable>() {
  const ref = useRef<T>(null);
  const following = useRef(true);
  // `away`: the user scrolled up (show a jump control); `unread`: content grew meanwhile (#2251).
  const [away, setAway] = useState(false);
  const [unread, setUnread] = useState(false);
  const onScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    const at = atBottom(e.nativeEvent);
    following.current = at;
    setAway(!at);
    if (at) setUnread(false);
  }, []);
  const onContentSizeChange = useCallback(() => {
    if (following.current) ref.current?.scrollToEnd({ animated: false });
    else setUnread(true);
  }, []);
  const follow = useCallback(() => {
    following.current = true;
    setAway(false);
    setUnread(false);
    ref.current?.scrollToEnd({ animated: false });
  }, []);
  return { ref, onScroll, onContentSizeChange, follow, away, unread };
}
