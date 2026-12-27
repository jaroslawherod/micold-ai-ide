# Research: Bottom of the Main Screen

## R1. Which controls show in the row

- **Decision**: two forms, chosen by the box's own measured width: the whole row from 600 px (`COMPOSER_ROW_MIN`), else "+", model and Send.
- **Rationale**: FR-002 names exactly two forms. Measured in M1 (Chromium): the seven controls with their usual English
  values fit in one line of a 610 px box with 15 to 25 px to spare (about 38 px with #3048's chips); Polish ones and longer values wrap to a second line, and a single
  value longer than the row shortens with an ellipsis. From 600 px a desktop window so keeps every control in reach without "+". The box is as wide as its pane less 30 px of padding (R13). With the
  list at its 300 px, on the desk:

  | Window | Pane, less the right column | Box | Form |
  |---|---|---|---|
  | 1920x1080 | 1620 − 340 | 1250 | wide |
  | 1440x900 | 1140 − 340 | 770 | wide, as the approved design draws it |
  | 1280x800 | 980 − 340 | 610 | wide |
  | 1024x800 | 724, no right column | 694 | wide |
  | 390x844 | 390 | 360 | narrow |
- **Rejected**: moving controls out one by one (a different row at every width, hard to learn and to test); measuring the chips'
  natural width (flips when a model's name changes); the window's breakpoint (wrong beside the drawer and the right column).

## R2. "+", then the choices

- **Decision**: `OverflowMenu` items may hold `choices`, shown in place of the items.
- **Rationale**: two presses (FR-002). Today's entry only reveals a chip, which has to be pressed again: three.
- **Rejected**: revealing chips in the narrow row (three presses, and no room); a nested fly-out (no room at 320 px); a dialog
  (heavier than a list of four to six).

## R3. Where the box says things

- **Decision**: all of it above the box, in one scroll area that gives way before the box does, but not below 96 px (or its content, if
  less). For that least height the conversation's lines yield whenever notes are shown (least height 0 at any view height),
  and its header too, only in a view lower than 384 px (`TRANSCRIPT_LOW_HEIGHT`).
- **Rationale**: the box is anchored to the bottom, so what grows above it never moves the row under the pointer, and the control row
  cannot be pushed out of view by pictures or the command list. FR-005 allows inside or above.
- **Height with an item waiting** (measured in M1, Chromium). With a question waiting at 375x667 `transcript-view` is 231 px.

  | Part | Header drawn | Low view with notes |
  |---|---|---|
  | transcript header and gap | 66 | 0 |
  | box | 117 | 117 |
  | gaps around the notes | 10 | 10 |
  | least transcript | 40 | 0 |
  | left for the notes | none | 104: a failed send (62) and the status line are whole |

  With the header (56), box (120 on a phone), notes of 96, the "Connection lost" banner (62 on a phone, 41 wide) and the gaps (50) the parts
  need 384 px: the header goes below that.
- **Measured again after the merge of #3048** (the composer on the kit's primitives; Chromium, light). The numbers in this section are the new ones
  where they are a constant; the two tables keep M1's, with a box of 117.

  | | Before | Wide row | "+", window from 600 px | "+", phone |
  |---|---|---|---|---|
  | box | 117 | 127 | 112 | 120 |
  | row of controls | 48 | 40 | 40 | 48 |
  | chip | 40 | 30 | 30 | 40 |

  A command with its reason is 49 px high, 67 where the reason takes two lines (46 before, in a list without the card around it).
- **`DESK_CHAT_HEIGHT` (304) and `MIN_SESSION_HEIGHT` (600) stay**: planned to rise by the box's growth, they turned out to be
  enough, as a view that low has no header. At 1440x500 `transcript-view` is 223 px, and 182 px with the app-wide connection banner:
  the box is whole in both.
- **Stated limit**: the notes' least height is also at most what the box leaves of the view, so the box is whole down to a view of
  its own height (112 to 127 px, more with a longer text or a wrapped row). Lower than that it scrolls in its own area. The transcript's least height cannot be part of the sum:
  on a full desk or a worker's transcript it is 96, not the tight 40, and any least height there would cut `composer-box`.
- **Lower still** (review round 1: at 844x390, 667x375 and 1024x420 the notes had 0 to 17 px and the box was cut): three more rules.
  1. An agent session on the desk has no `session-header` while `session-content` is lower than `SESSION_LOW_HEIGHT` (248 = header and
     gap 53, box 120, gaps 10, a notice 64). The desk's header above says the coordinator; Rename, Restart and End stay in All sessions,
     whose header has the way back and is always drawn, as is that of a session that is out of reach.
  2. While there are notes, `composer-notes` keeps one whole notice (`COMPOSER_NOTICE_MIN`, 64) or command (`COMPOSER_COMMAND_MIN`, 68)
     even where the box leaves less; `composer-scroll` gives it up and shows its end, the row with Send, which stays whole. While the field has the focus it is not moved: the field stays
     in view and Send is reached by scrolling, or with a keyboard whose Enter sends (not on a touch-only device; review round 2, A-F1).
  3. The desk's row of workers is not drawn while the desk's centre is lower than `DESK_WORKERS_MIN_HEIGHT` (276, from that row 64, the
     chat's padding 16, box 120, gaps 10, a notice 64): with one worker a refused send had 20 of its 62 px at 667x375 (review
     round 2, UI-F1). The sum leaves out the caption of a recovered session, which is rare and would only take from the notice, and the
     row goes by height alone, so also where the coordinator has no message box. The **Workers** tab, or the phone's **⋮** menu, opens the same list.

  | Window | `transcript-view` before, after | A failed send | "/" |
  |---|---|---|---|
  | 844x390 | 113, 166 | notice 41, box 115 of 116 | row whole, box 108 |
  | 667x375 | 80, 133 | notice 62, box 61: its row of controls | row whole, box 75 |
  | 1024x420 | 143, 196 | notice 41, box whole | row whole, box whole |

  Not covered: with a waiting item, windows this low have 20 to 39 px left for the chat, as before this feature.
- **The turn and the waiting messages** (#3001, merged from main; measured in Chromium):
  1. **Stop** is in the row beside Send, so a turn takes no height: `TURN_STRIP_HEIGHT` is gone. The row's usual values take 473 px, so
     Stop has its word from a box of 656 px (`COMPOSER_STOP_MIN`), else the icon alone. "Stopping…" (61 px) wrapped the row of a 610 px box (1280x800,
     the box 25 px higher), so it is then in the status line.
     In CI the icon (36 px with its gap) wrapped that row too (127 to 152 px), most likely as its words are wider; the same happens here with 0.25 px
     between the letters.
     Stop so takes no width of the wide row: it is over the end of its last line, where the model chip gives way to it, and the word also needs the
     measured room. Rejected: a gap kept for Stop at rest (it wraps such a row at rest too); a row that never wraps (Polish values are cut).
  2. The queue card and the turn's notice are above the notes and not in their scroll area: a reader has them without a message box, and the queue has a
     list of its own, whose header stays. The notes' room is the view less what these two keep.
  3. The queue's list gives way before the conversation's last lines. With a refused send and 20 waiting messages at 1280x800 the lines had 0 px beside
     a list of 152; they have 96, the list 56.
  4. At 667x375 (`transcript-view` 133 px) a queue on hold (92) or the turn's notice (93) left 31 or 25 px of the row with Send. They now
     take at most what the row (`COMPOSER_LEAST_HEIGHT`) leaves and scroll, and the notice in its short form is one line where that fits.
  5. A phone's gaps are `spacing.sm`, as #3001 had them.
- **Rejected**: pictures and the command list inside the box (then the box needs its own inner scrolling to keep the row); a fixed
  cap on the notes (flex order does it without a number); no least height (the notes shrink to a sliver on a phone with an item
  waiting, and a failed send goes unseen); taking the room from the waiting item (at 375x667 it is already at its least, 128 px); a higher
  `DESK_CHAT_HEIGHT` at all times (takes the item's room for notes that are rarely there).

## R4. The choices' state

- **Decision**: hooks called once in `Composer`; chip or menu entry only draws them.
- **Rationale**: a request, a refusal or the bypass confirmation would otherwise be lost when the form changes, and the menu would
  need a second copy of the rules (`repick` for the auto-mode notice, "Other model…").
- **Rejected**: chips mounted but hidden in the narrow form (focusable, announced); duplicating the logic.

## R5. Height cap of the plan usage

- **Decision**: at most 96 px and at most 15 % of the window's height; scrolls beyond that.
- **Rationale**: `caption` lines are 16 px, and at 240 to 300 px of list a usage with a daemon's name and warning takes two: 96 px show three
  daemons. The rest of the footer (padding, "All sessions", line, first status line) takes about 110 px. Heights left for the
  coordinators, wide, under the 48 px top bar and about 60 px of "New coordinator":

  | Window height | Cap | Footer | Coordinators |
  |---|---|---|---|
  | 900 | 96 | 206 | 586 |
  | 667 | 96 | 206 | 353 |
  | 420 | 63 | 173 | 139 |
  | 320 | 48 | 158 | 54 (one row) |

  In the phone's menu there is no top bar, and "New coordinator" scrolls with the list, so more is left.
- **Rejected**: pixels only (at 320 px high nothing is left of the list); a share only (at 1440 px high 216 px of usage); a number of
  daemons with "show more" (a press for what the spec keeps in reach by scrolling); letting the whole footer scroll (the connection could
  leave the view, against FR-008).

## R6. One reader of plan usage

- **Decision**: `usePlanUsages(ids)` in `PlanUsageStatus.tsx`, used by the strip per daemon and by the desk for all, called once per page.
- **Rationale**: the rail's mark needs every daemon's reading in one place for its state and words; the footer and the mark never
  show together, so one reader above both also keeps the reading when the list is collapsed or the phone's menu opens.
- **Rejected**: `PlanUsageStatus` in the footer plus a second reader for the mark (two rules for the same reading).

## R7. The mark's words on press

- **Decision**: the kit's `Tooltip` stays open on press.
- **Rationale**: the same words by hover, focus and press (FR-010). WebKit does not focus a button on a click, so focus alone does not cover
  touch there; the present long press ends after 1.5 s, too short for several lines.
- **Rejected**: a Paper `Menu` as popover (role `menu` without menu items fails axe); expanding the list on press (changes a stored preference
  for a look at the status); a dialog.

## R8. Connection line

- **Decision**: `StateMark` for dot and word, then the count in muted `caption`, as the coordinators' rows do.
- **Rationale**: reuse; more than colour (R-COLOR-4); equal to what is right above it. The mock's colours are illustrative.
- **Rejected**: a new dot primitive.

## R9. A mark on the menu button

- **Decision**: Paper's textless `Badge`, in the colour of the counts it stands for; words in the button's name.
- **Rejected**: a number (the spec asks for a small mark; three counts would be added up into one that the menu does not show).

## R10. Coordinator's name in the prompt

- **Decision**: derived in `SessionContent` from the snapshot (`coordinators[].runtime.session`).
- **Rejected**: a prop from `DeskChat` (the same session opened from All sessions would keep today's text, against FR-006).

## R11. What stays of the strip on the desk

- **Decision**: nothing. The sessions count, "Need you: N" and "Questions: N" are covered by "All sessions" and the rows' badges
  (spec, Assumptions). The collapsed rail's "All sessions" had no badge, so it gets one.

## R12. Colour of the plan warning

- **Decision**: the strip's: `error` role with "near the limit".
- **Rationale**: the spec says "as in today's strip"; the `warning` role is about 4:1 on white in the light theme, under R-COLOR-3 for text.
- **Rejected**: `warning` for the text; a new token.

## R13. Width of the message box

- **Decision**: the pane's full width less its padding, for every session, at every size; no upper limit. The transcript's text keeps
  `COLUMN_WIDTH`.
- **Rationale**: the user's words, "make the input wider to fill the whole space" (FR-017). The composer is shared (FR-006), so one
  rule holds on the desk and on All sessions. The padding is what the headers above keep too, so the edges line up.
- **Rejected**: the desk only (two looks of one box, against FR-006); edge to edge without the padding (the border would touch the
  dividers); widening the text as well (not asked, and against R-TCARD-1); a larger cap (leaves space unfilled on a large screen).
