// The breakpoint and the named widths and heights of the Client's layout. A right-to-left locale mirrors
// with no code change because no style names left or right (FR-016, lint rule, research R14).
import { useWindowDimensions } from "react-native";

/** The one breakpoint: from this width a screen uses its wide arrangement. */
export const BREAKPOINT = 600;

export const isWide = (width: number): boolean => width >= BREAKPOINT;

export function useLayout(): { width: number; wide: boolean } {
  const { width } = useWindowDimensions();
  return { width, wide: isWide(width) };
}

/** The Overview's grid (research R13): card min-width, gap, most cards per row. */
export const CARD_MIN_WIDTH = 280;
export const CARD_GAP = 16;
export const MAX_COLUMNS = 5;
/** The top bar's details panel and the status panel (3069). */
export const POPOVER_WIDTH = 320;
/** The smallest width a board column is read at, in px: below the sum of them the board scrolls sideways (3069 FR-204). */
export const BOARD_COLUMN_MIN_WIDTH = 200;
/** The least widths of the Workers table's columns whose words must not be cut: a time, and a pull request's chip. */
export const TIME_COLUMN_MIN_WIDTH = 75;
export const PR_COLUMN_MIN_WIDTH = 180;
/** The Workers table's own width under which its rows stack: six columns are not read in less (at 1280 beside
 * the desk's right column it has about 610). */
export const WORKERS_TABLE_MIN_WIDTH = 800;

/** The coordinator desk (#2989): the least width its pane keeps beside the drawer, the pane width from
 * which it has a right column, and that column's default width. */
export const DESK_MIN_PANE = 360;
export const DESK_SIDE_MIN_PANE = 800;
export const DESK_SIDE_WIDTH = 340;
/** The bounds of that column's width, which the user resizes from its default above. */
export const DESK_SIDE_MIN_WIDTH = 280;
export const DESK_SIDE_MAX_WIDTH = 720;
/** The height the desk's chat needs for a line and the whole composer: under a waiting
 * item the item gives way first, down to its own least height. The notice of a turn that does not stop
 * and waiting messages add the heights below, their gap included (#3001). */
export const DESK_CHAT_HEIGHT = 256;
export const TURN_OVERDUE_HEIGHT = 144;
export const QUEUE_FOLDED_HEIGHT = 68;
/** Two lines more: why the queue of an agent that does not run waits. */
export const QUEUE_HOLD_REASON_HEIGHT = 40;
export const DESK_ITEM_MIN_HEIGHT = 128;

/** `flexShrink` of what gives way before the message box: so much more than its own that a browser rounds its share
 * to nothing. */
export const YIELDS = 1_000_000;

/** The message box (#3030). From this box width its whole row of controls shows; below it the rest is in "+": the
 * row's usual English values fit in one line of it, longer ones wrap to a second. */
export const COMPOSER_ROW_MIN = 600;
/** From this width Stop has its word in that row (#3001), where the measured widths leave it room: the row's 473 with its
 * values, Stop (76), expand, Send, the gaps and the padding. Else the icon alone. Neither wraps the row, however wide the
 * words are (Composer). */
export const COMPOSER_STOP_MIN = 656;
/** The message box with its status line (127 and 23), and the least of it: its row of controls and the gap above. */
export const COMPOSER_HEIGHT = 150;
export const COMPOSER_LEAST_HEIGHT = 59;
/** The least height of what the message box says above itself (or its content's, if less, or what the box leaves):
 * one notice of three lines, or a command with its reason and most of the next. The most is this share of the transcript's view. */
export const COMPOSER_NOTES_MIN = 96;
export const COMPOSER_NOTES_MAX_SHARE = 0.5;
/** Where the box leaves less than that, one whole thing stays in view and the box gives way and scrolls: a notice of
 * two lines (62 measured), or a command with a reason of two lines (67). */
export const COMPOSER_NOTICE_MIN = 64;
export const COMPOSER_COMMAND_MIN = 68;
/** Below this height the transcript's view gives its text no least height, so that the message box stays
 * whole: the measured "Connection lost" banner (62 on a phone), COMPOSER_NOTES_MIN, the box (120 on a phone)
 * and the gaps (42). */
export const TRANSCRIPT_LOW_HEIGHT = 320;
/** Below this height the desk's centre has no row of workers above the chat, so that the message box and a notice fit:
 * that row (64), the chat's padding (16), the box (120), the gaps (10) and COMPOSER_NOTICE_MIN. */
export const DESK_WORKERS_MIN_HEIGHT = 276;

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

/** The widest prose is drawn in a conversation, in px (R-TCARD-1); tables, code and cards take the pane (3069 FR-201). */
export const COLUMN_WIDTH = 720;

/** A coordinator's state area (#3160): the file list's width, and the pane that shows it beside a file. */
export const STATE_LIST_WIDTH = 240;
export const STATE_SIDE_MIN_PANE = 640;
/** The most a project's implementation rules take before they scroll in their field (#3160). */
export const RULES_MAX_HEIGHT = 320;
