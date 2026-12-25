# Implementation Plan: Bottom of the Main Screen

**Branch**: `claude/project-thread-ejvzl2` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: [spec.md](spec.md), [design/approved.md](design/approved.md) ("Both, as mocked"), issue #3030.

## Summary

Two changes in `apps/client`, in one milestone and one PR:

1. `Composer.tsx` becomes one bordered box: the field on top, one control row inside it, a "+" menu when the
   box is narrow, and everything it has to say above it. Every session uses it, as today.
2. The desk drops `StatusBar`. Connection, daemons and plan usage move to the foot of the coordinator list
   (drawer and phone menu), to a mark on the collapsed rail, and what waits elsewhere marks the phone's menu
   button. `/sessions` keeps `StatusBar` as it is.

No Rust, protocol, storage or chart change. Names, states and wording: [contracts/desk-bottom-ui.md](contracts/desk-bottom-ui.md).
Decisions with their alternatives: [research.md](research.md) (R1 to R12).

## Technical Context

**Language/Version**: TypeScript, React 19, React Native Web (Expo, static export).

**Primary Dependencies**: react-native-paper, zustand, `@micold/protocol`. None added.

**Storage**: none. **Project Type**: web client.

**Testing**: Jest with Testing Library (`apps/client/tests/`), Playwright against the mock (`apps/client/e2e/`:
Chromium, Firefox, WebKit), one browser check against the real stack (row L26, `scripts/e2e/e2e-desk-browser.mjs`).

**Target Platform**: current Chromium, Firefox and Safari; widths from 320 px.

**Constraints**: theme tokens only; English and Polish; no new request, and plan usage read once a minute per
online daemon as today; the whole message box in view at 390x844 with an item waiting.

**Scale/Scope**: 3 new source files, about 17 changed.

## Constitution Check

| Principle | Before research | After design |
|---|---|---|
| I. Test-First | PASS: each behaviour gets a failing test first | PASS: *Test strategy*; real path in L26 |
| II. Multi-Session | PASS: drafts, pictures and sends stay keyed by session (`useDraft`) | PASS: no session state added |
| III. Worktree Integration | PASS: untouched | PASS |
| IV. Kubernetes, user-owned data | PASS: no runtime or data change | PASS |
| V. TypeScript client, Rust core | PASS: existing generated types and requests; strings through i18n | PASS |
| VI. Browser reach | PASS | PASS: mock e2e in three engines; press on the mark does not rely on focus (Safari, R7) |
| VII. Documentation | PASS: user guide in the same PR | PASS: *Documentation* |
| VIII. Reusable UI | PASS: kit first | PASS: `ActionChip` joins `src/ui/`; `OverflowMenu`, `Tooltip` and `IconAction` are extended, not copied |
| IX. Domain layout | PASS | PASS: status in `features/coordination/desk/`, composer where it is |

No violations, so Complexity Tracking is empty.

## Design rules used

From `docs/development/ui-design-rules.md` (`ui-design` skill, 2026-12-25): R-COMP-1 (#composer), R-CHIP-1 (#chips),
R-MENU-1 (#menus), R-BTN-1/2 (#buttons), R-INPUT-1 (#inputs), R-SHAPE-1 and R-ELEV-1 (#radius-and-elevation), R-SPACE-1..3
(#spacing-scale), R-TYPE-1/4 (#type-scale-and-roles), R-COLOR-1..4 (#colour-roles), R-DENS-1/2 (#density), R-ICON-1/2
(#iconography), R-STATE-3 (#empty-loading-and-error-states), R-BANNER-1 (#banners), R-THEME-1 (#light-and-dark), #coordinator-desk.

**Deviations**: none that the approved design does not carry. R-COMP-1 (no "+" menu, no commands or expand) and the round Send
contradict the approved mock, so the rules page changes in this PR (FR-016, *Documentation*). The plan warning keeps
the strip's colour (`error` role, 4.5:1) with "near the limit" (R12), so no new text colour is needed.

## Design

### Message box (FR-001 to FR-006)

All in `features/sessions/transcript/` unless named.

- **`Composer.tsx`**: two parts in a column.
  - *Notes* (`composer-notes`), above the box: from the top a failed send (`AppBanner tone="error"`), refused files and
    commands, the auto-mode notice, a refused mode, effort or model, pictures, the command list, and last one status line
    with "no connection" at its start and the send-keys hint at its end. Where Enter sends, that line keeps its
    height without the focus, so that a blur never moves what the pointer is on (today's reason, kept).
  - *Box* (`composer-box`): `surfaceContainerLow`, 1 px `outlineVariant`, `shape.large`, no shadow; the border is
    `primary` while the field has the focus. The field has no outline of its own and keeps its input, keys,
    history and height; a longer text scrolls in it. Under it the row `composer-actions`.
- **Row** (contract, *Row*): wide form from `COMPOSER_ROW_MIN` (680, new in `theme/layout.ts`) of the box's own
  measured width (`onLayout`; before the first layout, the window's width stands in). Below it the narrow form: "+",
  model, Send. The field is the same element in both, so a resize keeps the text, caret and focus. Chips shrink with
  an ellipsis (`flexShrink: 1`, `minWidth: 0`); "+", expand and Send do not.
- **Session choices**: `SessionChoiceChips.tsx` turns its three chips into hooks (`useModeChoice`,
  `useEffortChoice`, `useModelChoice`) that return the label, value, options, `onChange`, `repick`, `disabled`, the
  refusal and the dialog (bypass confirmation, model name). `Composer` calls them once and hands each to a `ChoiceChip` or
  to a "+" entry. A request, refusal or dialog so survives a change of form, and both forms do the same.
- **`src/ui/OverflowMenu.tsx`**: an item may have `choices` (value, options, `onChange`, `repick`). Picking it
  shows the choices in place of the items: "+", then "Mode: Default", is two presses (FR-002). It is a second Paper `Menu`
  under its own key, so that it is measured and placed anew. Escape closes it and "+" gets the keyboard back.
- **`src/ui/ActionChip.tsx`** (new, exported): the one chip look of R-CHIP-1 (`shape.small`, `labelMedium`,
  `surfaceContainer`, 40 px target), with an optional icon, a visible `text` beside the full accessible `label`, and the label in a
  tooltip. Attach and Commands are `ActionChip`s, and `ChoiceChip` draws its anchor with it. The phone's model chip shows
  "Default" and is named "Model: Default".
- **`SplitSendButton`, `LargeEditor`, `attachments`, `commands`, `useInputHistory`**: unchanged.
- **Heights** (`TranscriptView.tsx`): the notes and the box are two scroll areas in one column, `composer-notes` with
  `flexShrink: 1000` and `composer-scroll` (around the box) with `flexShrink: 1`. In a low window the notes give way first and
  scroll, the box stays whole, and only a window too low for the box itself scrolls the box. `CommandPalette` scrolls its
  highlighted row into view. `DESK_CHAT_HEIGHT` rises from 304 by the box's growth (about 40, set from the measured
  height); the removed strip gives that height back. `MIN_SESSION_HEIGHT` rises by the same.
- **Coordinator's name** (FR-006): `SessionContent` finds the coordinator whose `runtime.session` is this session in the
  snapshot and passes its name through `TranscriptView` as `coordinator`; the placeholder is then
  `composer.placeholderCoordinator`. It therefore also holds for that session opened from All sessions.

### Status in the list (FR-007 to FR-009)

- **`features/platform/navigation/PlanUsageStatus.tsx`**: its reading and wording are split from its drawing. `usePlanUsages(ids)`
  reads every given daemon now and each minute, drops a reading that fails, and clears all when an id goes;
  `planReading(...)` gives the headline line, every window's line and whether one warns. `PlanUsageStatus` uses both and
  renders as today, so `/sessions` does not change.
- **`features/coordination/desk/DeskStatus.tsx`** (new): `useDeskStatus()` derives [the status](data-model.md#desk-status)
  once, in `useCoordinatorDrawer`; `DeskStatus` draws it. The drawer's `footer` becomes "All sessions", a 1 px `outlineVariant`
  line, then the status. `NavigationDrawer` and `ModalDrawer` already pin the footer under the scrolling body, so
  the phone's menu needs nothing more.
- First line: `StateMark` (dot and word) and the daemon count in muted `caption`. Then one row per online daemon with a
  reading: its name (`CutText`, only with several online), then the usage. Each row keeps the hover title and the
  accessible name with every window.
- **Height cap** (FR-008): the plan rows are in their own scroll area of at most
  `min(DESK_PLAN_MAX_HEIGHT, DESK_PLAN_MAX_SHARE × window height)`: **96 px** (six `caption` lines) and **15 %**, new in
  `theme/layout.ts`. It is a named region and takes the keyboard only while it has more than it shows. The first
  line is outside it. Worked out in R5: at 1440x900 three daemons with wrapped lines fit; in a window 420 px high the
  coordinators keep about 140 px, in one 320 px high one row.
- `Desk.tsx` stops rendering `StatusBar`.

### Collapsed list (FR-010, FR-011)

- `NavigationRail` gets an optional `foot` between the destinations and the expand control, and `ShellDrawer` an optional
  `railFoot`; only the desk passes it.
- The mark (`desk-status-mark`, in `DeskStatus.tsx`) is an `IconAction` with one glyph per state (contract, *Mark*); `IconAction` gets
  `tone="danger"` for two of them. Its label is the whole status in words, one line each.
- **`src/ui/Tooltip.tsx`** gets `press`, passed on by `IconAction` as `tipOnPress`: a press keeps the tip open until a second
  press, a press elsewhere or Escape (overlay stack). The tip is placed by its measured height instead of the fixed 32 px, so
  several lines at the foot open upwards inside the window.
- **"All sessions" on the rail gets its badge**: `useCoordinatorDrawer` computes the waiting count once
  (`triage(...).counts["needs-you"]`) and gives it to the footer entry and to the `all-sessions` destination, with
  `desk.allSessions.waiting` as its words. `RailDestination.badge` exists already.

### Phone's menu button (FR-012)

`waits` = the waiting count above is not 0, or `needsYouCounts` has a count for a coordinator other than the selected one.
`ShellDrawer` gets `waits?: boolean`; `AppShell`, only for the modal drawer, passes it to `TopAppBar` as `navigation.mark` (Paper
`Badge`, 8 px, no text, hidden from screen readers) and names the button `shell.nav.openWaits`. It is derived from the
snapshot, so it goes with the last waiting item.

### Texts (FR-013)

New ids in `en.json` and `pl.json`, listed in the contract. Existing ids and their texts stay, as the strip uses them.
`composer.menuMode` and `composer.menuEffort` go with their only use.

### Requirement map

| Requirement | Where |
|---|---|
| FR-001 to FR-005 | *Message box*; contract *Row*, *Notes*, *"+" menu* |
| FR-006 | *Message box*, coordinator's name |
| FR-007 to FR-009 | *Status in the list*; data model |
| FR-010, FR-011 | *Collapsed list*; badges and rows of 2989 unchanged |
| FR-012 | *Phone's menu button* |
| FR-013, FR-014 | *Texts*; *Design rules used* |
| FR-015 | *Test strategy*, E1 to E11 |
| FR-016 | *Documentation* |

## Test strategy

Each row is written first and seen failing. No Rust changes, so no core unit test.

| Layer | What | Covers |
|---|---|---|
| Jest `tests/ui/` | `ActionChip` text against name; `OverflowMenu` choices (two presses, repick, Escape, focus back); `Tooltip` press, second press, Escape, placed by height | FR-002, FR-004, FR-010 |
| Jest `sessions/transcript/` | `composerLayout`: both forms by measured width, field kept on change of form, notes above the box, coordinator's prompt; `modeChip`, `modelChip`, `attachments`, `commandPalette`, `largeEditor`, `readOnly` adapted, each choice also from "+" | FR-001 to FR-006 |
| Jest `coordination/desk/` | `deskStatus` (new): every state of the data model, several daemons, warning, failed reading, reconnect; `coordinatorList`: footer, rail badge, `waits` rule | FR-007 to FR-012 |
| Jest `platform/` | `planUsage`, `statusBar`, `home` unchanged and green; `NavigationRail` foot; `TopAppBar` mark | FR-007, FR-010, FR-012 |
| Jest `i18n/` | catalogue completeness | FR-013 |
| Playwright, mock, 3 engines | E1 to E11 below | FR-015, SC-001 to SC-005 |
| Pixel (`e2e/visual/screens.ts`) | new screens `desk`, `desk-menu`, `desk-status-warning`, `desk-rail`; `composer-menu` opens "+" narrow and the mode chip wide; four variants each | FR-014, SC-005 |
| Real stack, row L26 | in `e2e-desk-browser.mjs`: with a real daemon connected, `desk-status` says Connected and counts it online, the desk has no `status-bar`, and the running coordinator's `composer-box` names it and takes text | Principle I |
| Quickstart §B | visual pass | FR-014 |

### End-to-end tests (`apps/client/e2e/desk-bottom.spec.ts`, new)

E1 to E3 run at 1440x900 and 390x844.

- **E1** "nothing is below the message box, and no view of the desk has the strip"
- **E2** "attach, commands, mode, effort, model, expand and send work by pointer, each within two presses"
- **E3** "the same seven work by keyboard alone"
- **E4** "the list says the connection, the daemons online and each plan with its reset, and warns in words", one of two
  daemons offline, then both online; also in the phone's menu without scrolling
- **E5** "many daemons in a low window scroll the plan lines; the connection, All sessions and a coordinator stay in view" (1024x420)
- **E6** "a lost connection says only Not connected, and the rest returns without a reload"
- **E7** "the collapsed list has a mark that tells its state on hover, focus and press, and All sessions keeps its count"
- **E8** "another coordinator's question and the waiting sessions open in one press wide, two on a phone" (also at 1024x800, where the question may take two)
- **E9** "the phone's menu button is marked while something waits elsewhere, and not for the selected coordinator"
- **E10** "at 320 px and in Polish nothing scrolls sideways, with long coordinator, model and daemon names"
- **E11** "a half-written message keeps its text and focus when the box changes form"

Extended: `rtl.spec.ts` "the coordinator desk mirrors and passes axe" (box, status, rail mark), `pseudo.spec.ts` "…the coordinator
list, its dialog and the desk", `desk.spec.ts` "a long question at …" (the whole `composer-box` in view, no longer only the
prompt). Adapted to the new layout, same assertions of behaviour: `composer.spec.ts`, `composer-enter.spec.ts`,
`composer-history.spec.ts`, `phone.spec.ts` (two composer tests), `new-session-picker.spec.ts`, `helpers.ts` (`pickFromComposerMenu`),
`tests/support/composerMenu.ts`. `navigation.spec.ts` and `overview.spec.ts` keep testing the strip on `/sessions`, untouched (FR-007).

## Documentation (FR-016)

- `docs/user-guide/web-client.md`: "The composer", "Effort", "Model" and "Changing it later" where they name the bar or the + menu, "Status bar" and "Claude plan usage" (on All
  sessions; on the desk under the list), "Need you: N", the rail's paragraph.
- `docs/user-guide/coordinators.md`: the list's status and its mark when collapsed, "On a phone" (menu, mark), the badge paragraph
  that names "Questions: N".
- `docs/development/ui-design-rules.md`: R-COMP-1 rewritten (box, row, "+" below `COMPOSER_ROW_MIN`, nothing below it, the round Send as its one
  exception to R-SHAPE-1 and R-BTN-1, the box as the field's outline for R-INPUT-1); the intro names `design/approved.md` as the
  reference for the composer in place of `layout-1.html`; *Coordinator desk* gets the status, its cap, the rail mark and the menu mark; the kit table gets `ActionChip`.

## Milestones

One, **M1**: the whole feature, one PR (ledger D2). The box and the status are independent, but the strip can only go
when both hold (User Stories 1 to 3 are all P1), and they share the height budget of the phone's desk. Order inside it: kit
(`ActionChip`, `OverflowMenu`, `Tooltip`), composer, status and list, shell marks, desk without the strip, e2e, docs.

## Project Structure

```text
specs/3030-desk-bottom/   plan.md research.md data-model.md quickstart.md contracts/desk-bottom-ui.md

apps/client/
├── src/ui/                                  ActionChip.tsx (new), OverflowMenu, Tooltip, IconAction, index.ts
├── src/theme/layout.ts                      COMPOSER_ROW_MIN, DESK_PLAN_MAX_HEIGHT, DESK_PLAN_MAX_SHARE, DESK_CHAT_HEIGHT
├── src/features/sessions/                   SessionContent; transcript/: Composer, TranscriptView, ChoiceChip,
│                                            SessionChoiceChips, CommandPalette
├── src/features/coordination/desk/          DeskStatus.tsx (new), CoordinatorList, Desk
├── src/features/platform/                   navigation/PlanUsageStatus; shell/: AppShell, NavigationRail, TopAppBar
├── app/(app)/sessions.tsx                   MIN_SESSION_HEIGHT
├── src/i18n/{en,pl}.json, eslint-suppressions.json (pruned)
├── tests/…                                  see Test strategy
└── e2e/                                     desk-bottom.spec.ts (new), visual/screens.ts, the adapted specs
scripts/e2e/e2e-desk-browser.mjs             row L26
docs/                                        see Documentation
```

**Structure Decision**: the existing client layout; no new folder.

## Complexity Tracking

None.
