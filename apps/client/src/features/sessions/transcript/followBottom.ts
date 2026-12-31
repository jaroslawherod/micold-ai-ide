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
  // While a reader's place is being put back (#3046), the scrolling is not the reader's.
  const holding = useRef(false);
  const seen = useRef("");
  const last = useRef<{ y: number; height: number } | null>(null);
  // `away`: the user scrolled up (show a jump control); `unread`: output arrived meanwhile (#2251).
  const [away, setAway] = useState(false);
  const [unread, setUnread] = useState(false);
  // How many times the newest output changed since the user left the bottom.
  const [unreadCount, setUnreadCount] = useState(0);
  const onScroll = useCallback((e: NativeSyntheticEvent<NativeScrollEvent>) => {
    if (holding.current) return;
    const at = atBottom(e.nativeEvent);
    const seen = { y: e.nativeEvent.contentOffset.y, height: e.nativeEvent.layoutMeasurement.height };
    // A view that changes height (a banner above it) reports a position short of the bottom at the
    // offset it had: nobody scrolled, so it does not stop the following. It can report so more than
    // once before its layout is here, so the height from before is kept until the position moves (#3377).
    const resized = last.current !== null && seen.y === last.current.y && seen.height !== last.current.height;
    if (!resized) last.current = seen;
    if (at) following.current = true;
    else if (!resized) following.current = false;
    setAway(!following.current);
    if (at) {
      setUnread(false);
      setUnreadCount(0);
    }
  }, []);
  const onContentSizeChange = useCallback(() => {
    if (following.current) ref.current?.scrollToEnd({ animated: false });
  }, []);
  useEffect(() => {
    // Empty while the transcript opens, and unchanged when it has loaded again: nothing is new.
    if (latest === "" || latest === seen.current) return;
    seen.current = latest;
    if (!following.current) {
      setUnread(true);
      setUnreadCount((n) => n + 1);
    }
  }, [latest]);
  const follow = useCallback(() => {
    following.current = true;
    setAway(false);
    setUnread(false);
    setUnreadCount(0);
    ref.current?.scrollToEnd({ animated: false });
  }, []);
  /** Stops following, as when the reader scrolled up at `last` with `count` outputs unread (#3046). */
  const leave = useCallback((last: string, count: number) => {
    following.current = false;
    seen.current = last;
    setAway(true);
    setUnread(count > 0);
    setUnreadCount(count);
  }, []);
  return { ref, onScroll, onContentSizeChange, follow, leave, following, holding, away, unread, unreadCount };
}
