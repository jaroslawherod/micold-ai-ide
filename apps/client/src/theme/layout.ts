// Logical (start/end) layout helpers (FR-016): a right-to-left locale mirrors with no code change
// because no style in the Client names left or right (lint rule, research R14).
import { useWindowDimensions, type ViewStyle } from "react-native";

/** The one breakpoint: from this width a screen uses its wide arrangement. */
export const BREAKPOINT = 600;

export const isWide = (width: number): boolean => width >= BREAKPOINT;

export function useLayout(): { width: number; wide: boolean } {
  const { width } = useWindowDimensions();
  return { width, wide: isWide(width) };
}

export const insetStart = (value: number): ViewStyle => ({ start: value });
export const marginInline = (value: number): ViewStyle => ({ marginStart: value, marginEnd: value });
export const paddingInline = (value: number): ViewStyle => ({ paddingStart: value, paddingEnd: value });

/** The Overview's grid (research R13): card min-width, gap, most cards per row. */
export const CARD_MIN_WIDTH = 280;
export const CARD_GAP = 16;
export const MAX_COLUMNS = 5;
/** The sidebar's width in the wide arrangement. */
export const SIDEBAR_WIDTH = 300;

/** The coordinator desk (#2989): the least width its pane keeps beside the drawer, the pane width from
 * which it has a right column, and that column's width. */
export const DESK_MIN_PANE = 360;
export const DESK_SIDE_MIN_PANE = 800;
export const DESK_SIDE_WIDTH = 340;
/** The height the desk's chat needs for its headers, a line and the whole composer: under a waiting
 * item the item gives way first, down to its own least height. A turn in progress and waiting messages
 * add the heights below, their gap included (#3001). */
export const DESK_CHAT_HEIGHT = 304;
export const TURN_STRIP_HEIGHT = 56;
export const TURN_OVERDUE_HEIGHT = 144;
export const QUEUE_FOLDED_HEIGHT = 68;
/** Two lines more: why the queue of an agent that does not run waits. */
export const QUEUE_HOLD_REASON_HEIGHT = 40;
export const DESK_ITEM_MIN_HEIGHT = 128;

/** The most the list of a session's waiting messages takes above its composer; the second under other
 * content (the phone's desk). A longer one scrolls. */
export const QUEUE_MAX_HEIGHT = 200;
export const QUEUE_MAX_HEIGHT_TIGHT = 96;
/** The list's limit while a message is edited in it: the form with its Save and Cancel is in view. */
export const QUEUE_EDIT_MAX_HEIGHT = 320;

/** Cards per row in `width`: `clamp(floor((width + gap) / (min + gap)), 1, 5)`, one when narrow. */
export function gridColumns(width: number, wide: boolean): number {
  if (!wide) return 1;
  return Math.min(MAX_COLUMNS, Math.max(1, Math.floor((width + CARD_GAP) / (CARD_MIN_WIDTH + CARD_GAP))));
}
