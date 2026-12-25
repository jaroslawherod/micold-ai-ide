# Research: Bottom of the Main Screen

## R1. Which controls show in the row

- **Decision**: two forms, chosen by the box's own measured width: the whole row from 680 px, else "+", model and Send.
- **Rationale**: FR-002 names exactly two forms. The box is 720 px wide at 1440x900 with the list open and the right column shown
  (1440 − 300 − 340 − 30, capped at `COLUMN_WIDTH`), where the approved design draws the wide form. The seven controls with their usual
  values need about 650 px in English and slightly more in Polish; longer values shorten with an ellipsis.
- **Rejected**: moving controls out one by one (a different row at every width, hard to learn and to test); measuring the chips'
  natural width (flips when a model's name changes); the window's breakpoint (wrong beside the drawer and the right column).

## R2. "+", then the choices

- **Decision**: `OverflowMenu` items may hold `choices`, shown in place of the items.
- **Rationale**: two presses (FR-002). Today's entry only reveals a chip, which has to be pressed again: three.
- **Rejected**: revealing chips in the narrow row (three presses, and no room); a nested fly-out (no room at 320 px); a dialog
  (heavier than a list of four to six).

## R3. Where the box says things

- **Decision**: all of it above the box, in one scroll area that gives way before the box does.
- **Rationale**: the box is anchored to the bottom, so what grows above it never moves the row under the pointer, and the control row
  cannot be pushed out of view by pictures or the command list. FR-005 allows inside or above.
- **Rejected**: pictures and the command list inside the box (then the box needs its own inner scrolling to keep the row); a fixed
  cap on the notes (flex order does it without a number).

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
