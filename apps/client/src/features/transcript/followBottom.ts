// Keeps a scroll view on its newest content (2174 FR-027, Review A M1b F2): it starts at the bottom,
// stays there while content grows, and stops following once the user scrolls up to read; scrolling
// back to the bottom, or `follow()` (a send), follows again.
import { useCallback, useRef } from "react";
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
  const onScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    following.current = atBottom(e.nativeEvent);
  }, []);
  const onContentSizeChange = useCallback(() => {
    if (following.current) ref.current?.scrollToEnd({ animated: false });
  }, []);
  const follow = useCallback(() => {
    following.current = true;
    ref.current?.scrollToEnd({ animated: false });
  }, []);
  return { ref, onScroll, onContentSizeChange, follow };
}
