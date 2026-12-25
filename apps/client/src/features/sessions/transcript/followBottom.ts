// Keeps a scroll view on its newest content (2174 FR-027, Review A M1b F2): it starts at the bottom,
// stays there while content grows, and stops following once the user scrolls up to read; scrolling
// back to the bottom, or `follow()` (a send), follows again.
import { useCallback, useEffect, useRef, useState } from "react";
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

/** `latest` names the newest output: unread is about it, not about size, which also changes when
 *  content already there is mounted (#2370). */
export function useFollowBottom<T extends Scrollable>(latest: string) {
  const ref = useRef<T>(null);
  const following = useRef(true);
  const offset = useRef<number | null>(null);
  // `away`: the user scrolled up (show a jump control); `unread`: output arrived meanwhile (#2251).
  const [away, setAway] = useState(false);
  const [unread, setUnread] = useState(false);
  // How many times the newest output changed since the user left the bottom.
  const [unreadCount, setUnreadCount] = useState(0);
  const onScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    const at = atBottom(e.nativeEvent);
    const unmoved = offset.current === e.nativeEvent.contentOffset.y;
    offset.current = e.nativeEvent.contentOffset.y;
    // A view that shrank (a banner above it) reports the offset it had, now short of the end. That is
    // not the user reading further up: keep following, and `onContentSizeChange` scrolls down.
    if (!at && unmoved && following.current) return;
    following.current = at;
    setAway(!at);
    if (at) {
      setUnread(false);
      setUnreadCount(0);
    }
  }, []);
  const onContentSizeChange = useCallback(() => {
    if (following.current) ref.current?.scrollToEnd({ animated: false });
  }, []);
  useEffect(() => {
    if (!following.current) {
      setUnread(true);
      setUnreadCount((n) => n + 1);
    }
  }, [latest]);
  const follow = useCallback(() => {
    following.current = true;
    offset.current = null; // Where it was before the jump says nothing about the next position.
    setAway(false);
    setUnread(false);
    setUnreadCount(0);
    ref.current?.scrollToEnd({ animated: false });
  }, []);
  return { ref, onScroll, onContentSizeChange, follow, away, unread, unreadCount };
}
