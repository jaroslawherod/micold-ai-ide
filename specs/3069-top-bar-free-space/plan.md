# Implementation Plan: Use the Free Space

**Branch**: `claude/project-thread-kqxbdw` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

## Summary

One top bar per screen, filled by the shown screen through a small slot store; the desk, session and transcript headers
go. The status under the coordinator list becomes one pressable line with a popover. Go to is deleted. Part 2 (M2)
widens content, hides the side column, and redraws the board, All sessions and Workers.

## Technical Context

**Language**: TypeScript, React Native for web (Expo), React Native Paper. **Storage**: browser preferences only (M2).
**Testing**: Jest (`apps/client/tests`), Playwright mock export (`apps/client/e2e`, Chromium/Firefox/WebKit).
**Scope**: `apps/client` and docs. No server, daemon, protocol, token or Rust change. `settings.tsx` loses Go to only.
**Constraints**: CI fonts are wider than local ones, so the bar decides what fits from measured widths only.

## Constitution Check

| Principle | Result |
|---|---|
| I Test-first | Each task has its failing test first (tasks.md). |
| II Multi-session | One `SessionContent` is mounted per page; the bar follows the open session, which follows pane focus. Kept terminals publish nothing. |
| VI Web reach | Pointer, touch, keyboard, RTL; no browser shortcut added. |
| VII Docs | User guide, client.md and the design rules change in the same PR. |
| VIII UI components | One new primitive per need (`AppPopover`; M2 `AppTable`); no one-off surfaces. |
| IX Layout | The slot lives in `features/platform/shell/`; feature parts stay in their feature. |

III, IV, V unaffected. No violations.

## Design

### The bar (contracts/bar-slot.md)

- `AppShell` provides a per-shell slot store; screens publish parts with `useBarPart(source, part)` from
  components inside `AppShell`'s children (`Home` and `Desk` render `AppShell` themselves, so a hook there is
  above the provider; without a provider the hook warns in development); a new
  `ContextBar` is the only subscriber and renders them inside `TopAppBar`. Publishers never subscribe, so the bar
  re-rendering cannot re-render the page or the transcript. Composer drafts stay inside the composer: typing publishes
  nothing.
- **State is not lifted.** `TranscriptView` keeps run status, usage, activity and `showRaw`, and publishes what it
  draws today in `TranscriptHeader` as source `run`. `SessionContent` publishes source `session` (back, path, state,
  menu). The desk's `Coordinator` and `Overview` publish source `screen`. Parts are data (contracts), not nodes,
  so `ContextBar` can drop path parts and collapse the filters.
- State (FR-023): `run.state` if present and (no coordinator, or it is running); else `session.state` /
  the coordinator's mark. A pure `barState()` with a table test.
- Menu (FR-008): paste and side by side are menu items; their checks and dialog live in hooks in
  `SessionContent`. `session.menu` then `screen.menu`, one `OverflowMenu`; `session-menu` and `desk-menu` keep their
  testIDs on it (`desk-menu` on the desk, `session-menu` elsewhere). On a phone Settings and Sign out are appended.
- Fit (FR-011): pure `barFit(width, measured)` returns what to drop; widths come from `onLayout` of each droppable
  piece (product name, figures, globals, path lead, filters), cached per label. Names are `flexShrink` + `CutText`.
- Notices (FR-010): read-only, start/restart failure, start failure, binding notice and env names stop being header
  text. Failures and notices are `AppBanner`s above the content, drawn by their owners where the header was; env
  names go to the details panel.
- Level-down views (FR-005): `DeskView` and `WorkerTranscript` lose their back rows and publish nothing;
  `Coordinator` alone publishes `screen`, computing back and title from the shown worker or view.
- Default parts (Runs, Changes, Settings excluded): home link and global actions, as today without Go to.

### Popover and status

- New `ui/AppPopover`: Paper `Menu` with `AppMenu`'s surface, `useMenuOverlay` (Escape, focus return), mounted only
  while open, `role="dialog"` with a label, focusable body. Width constant in `theme/layout.ts`. It closes when its
  `subject` (coordinator or session id) changes. **Its children take plain props**: a Paper Portal drops the intl,
  API and snapshot contexts, so hooks run in the publisher (`CoordinatorModels` gets a `useModelLines` hook).
- `DeskStatus`: pure `planEntries(usages)` groups daemons by windows, percents, resets and warning;
  `closedPercent()` implements FR-014. The line opens `AppPopover`; the rail's mark opens the same; the phone's
  drawer footer already renders `DeskStatus`. `DESK_PLAN_MAX_HEIGHT`/`_SHARE` are removed.

### Go to

Delete `QuickSwitcher.tsx`, `filterEntries`, the `switcher` shortcut entry and its wiring (`AppShell`,
`useSessionActions.onGoTo`, `settings.tsx`), and `switcher.*`, `shell.goTo`, `shortcuts.switcher` strings.
`switcherEntries` stays (next/previous session and the breadcrumb use it); rename it `sessionEntries`.

### Filters

`useSessionFilter` (zustand, memory only, in `sidebarState.ts`) holds the chosen filter. Pure
`filterTriage(board, filter)` in `triage.ts` filters session lines and drops empty cards. Counts are `board.counts`
(All = sum). `AppChip` gains `selected` (R-CHIP-1). The heading and count row leave `Overview`.

### Heights (`theme/layout.ts`)

`SESSION_LOW_HEIGHT` and `HEADER_HEIGHT` go; `TRANSCRIPT_LOW_HEIGHT` and `DESK_CHAT_HEIGHT` drop by the header
heights they contain (about 320 and 256; the final values are measured). `DESK_WORKERS_MIN_HEIGHT` stays.

### Part 2 (M2)

| Story | Change |
|---|---|
| 4 | `TranscriptView` column loses `maxWidth`; prose blocks alone keep `COLUMN_WIDTH`, start-aligned; tables and code scroll in their block. |
| 5 | `preferences.sideHidden` and `preferences.wideSideShown` (the board's and the Workers view's; both persisted like `drawerCollapsed`, default false); bar toggle; the compact layout's Needs you button and menu views serve the hidden column. |
| 6 | `BoardColumn` flexes with a minimum width; card actions move into an `OverflowMenu`. |
| 7 | `Overview` places cards by a pure `masonry(heights, columns, gap)` in one container (DOM order and focus kept); `StatusBar.tsx` is deleted and `DeskStatus` joins `useShellDrawer`'s footer. |
| 8 | `AttentionList` shows 3 and a "Show N more" toggle. |
| 9 | New `ui/AppTable` (`role="table"`); `ChildrenPane` uses it when wide, stacked rows on a phone. |

## UI design rules (`docs/development/ui-design-rules.md`)

Cited: `#principles` R-PRIN-1..3; `#spacing-scale` R-SPACE-1..3; `#type-scale-and-roles` R-TYPE-1,2,4;
`#radius-and-elevation` R-SHAPE-1, R-ELEV-1,2; `#colour-roles` R-COLOR-1..4; `#density` R-DENS-1; `#menus` R-MENU-1
(popover surface); `#chips` R-CHIP-1 (filters); `#banners` R-BANNER-1; `#empty-loading-and-error-states`
R-STATE-1..3; `#toolbars` R-TOOL-1; `#transcript-cards` R-TCARD-1 (M2); `#coordinator-desk`.

- Tokens: bar `surface` / `surfaceContainer` when scrolled, group gap `sm`, names `titleMedium`, figures and path
  lead `bodySmall` `onSurfaceVariant`; selected view or filter `primaryContainer`; popover `surfaceContainerLow`,
  `shape.medium`, level 2.
- Loading: no state or counts before the snapshot (never 0). Empty filter: `EmptyState` with the filter kept.
- Rules edited with the code (FR-022, FR-210): R-TOOL-1 (the bar carries the screen's identity and views; icon
  buttons as `IconAction` draws them), R-PRIN-2 (chrome is one bar; M2 width), *Coordinator desk* header, views,
  status and plan-scroll bullets (and its pointer to the 3030 design); M2 also R-TCARD-1 and the right column.
- Deviations: the look is what the user approved; no progress bar (the mock's is not specified).

## Tests that change

- Playwright: `topbar`, `shortcuts`, `desk`, `desk-bottom`, `rtl`, `default-models`, `pseudo`, `visual/screens.ts`,
  `drawer`, `sidebar`, `dialogs`, `phone`, `md3`, `screenshots`, `transcript-state`, `terminal`, `overview`,
  `navigation`, `changes`, `session-restart-refresh`, `new-session-picker`, `new-session-row`, `worktree-session`,
  `issue-confirmation`, `coordinator-workers`, `helpers.ts`, and `scripts/e2e/e2e-desk-browser.mjs` (real stack; M2 adds hide side column and reload, the Workers table, All
  sessions' sidebar status and no foot bar). New: `contextbar.spec.ts` (SC-001, SC-002).
- Jest: `sessionHeader`, `SessionContent`, `TranscriptView`, `rawEvents`, `attachments`, `composerLayout`,
  `deskHeader`, `desk`, `deskNarrow`, `deskStatus`, `coordinatorList`, `coordinatorFlows`, `coordinatorChoices`,
  `coordinatorModels`, `workerPod`, `ui/IconAction`, `navigation/matches` (M1), `statusBar` (M2), `board`, `AppShell`, `useShellDrawer`, `home`, `index`, `dialogsEscape`,
  `shortcuts`, `kit`; delete `switcher`. Component tests that render a header alone render inside a test harness that
  mounts the slot store and `ContextBar`.
- Kept testIDs: `coordinator-state`, `coordinator-tab-*`, `desk-menu`, `desk-needs-badge`, `coordinator-projects`,
  `session-title`, `breadcrumb-*`, `session-menu`, `session-back`, `child-back`, `desk-view-back`, `desk-status*`,
  `transcript-usage`, `status-pill`. Gone: `desk-header`, `session-header`, `transcript-header`, `quick-switcher*`.

## Documentation

`docs/user-guide/web-client.md` (top bar, status, shortcuts, no Go to), `coordinators.md` and `orchestrator-mode.md` (the header), `docs/development/client.md` (slot, popover,
status), design rules above.

## Project Structure

```text
specs/3069-top-bar-free-space/  spec.md plan.md research.md data-model.md contracts/bar-slot.md quickstart.md tasks.md
apps/client/src/features/platform/shell/  barSlot.tsx, ContextBar.tsx, barFit.ts, barState.ts (new)
apps/client/src/ui/AppPopover.tsx (new), AppTable.tsx (M2)
```
