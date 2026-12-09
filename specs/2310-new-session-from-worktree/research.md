# Research: 2310 new session from a worktree

## R1. Where the row action lives
Decision: an `IconAction` (`icon="plus"`, `tabbable={false}`, `testID="location-new-session"`) in
`WorktreeRowContent` next to `location-changes`, fed by a new `onNewSession(row)` prop, like
`onOpenChanges`/`onOpenSetup`. It reuses TreeView's Shift+F10 handling, so FR-002 needs no new key code.
Rejected: a context-menu entry only (not discoverable, the issue is about discoverability); a hover-only
button (fails touch and keyboard); a button inside the session list (not on the worktree row).

## R2. How the dialog is told "fixed to this worktree"
Decision: reuse `locationId` (the worktree the dialog is for, today a just-created one). Entry step =
`locationId ? details : picker`. The `pending` wait for a worktree not yet in the feed stays.
Rejected: a new `startStep` prop (two props that must agree); `preferredLocationId` (it is only a
preselection and opens the picker, FR-004).

## R3. Pure list model
Decision: `worktreeChoices.ts` exports `isUsable(location)` (status not `missing`/`prunable`),
`liveChoices(snapshot, connection)`, `pickerModel(...)`, `moveSelection(...)`. Pure so every branch of
FR-005..FR-010 is a jest unit test (diff coverage counts jest only).
Rejected: logic inside the component (branches reachable only through renders, slow and indirect).

## R4. Agent row and mode dropdown
Decision: shared `SegmentedChoice` (Pressable segments, `radiogroup`/`radio` roles, `aria-checked`,
roving arrow keys) and `SelectField` over Paper `Menu`, registered in `platform/dialogStack` like
`OverflowMenu` so Escape closes the menu alone. Paper `SegmentedButtons` is rejected: its web a11y roles are not guaranteed to be
`radio` with `aria-checked`, which the stack specs and `pseudo.spec.ts` select by (Choice needed the same fix, #2205).
Native `<select>` rejected: not available in React Native, no hint rendering.

## R5. Fitting 1280x720 without scroll
Decision: drop `Dialog.ScrollArea` and the 360 px cap for Details at normal heights; keep a scroll
container with `maxHeight` of the viewport minus chrome so phone widths scroll instead of clip
(Edge Cases). First prompt is 3 lines. Measured by the mock spec at 1280x720.

## R6. "+ New worktree…" from the drawer
Decision: optional prop `onNewWorktree(project: Project)` on the dialog (`NewWorktreeDialog` takes a
required `project`). The drawer's New session is hosted in `app/(app)/index.tsx` (`overviewDialog`) and
Settings, not in `Sidebar`, whose own `dialog.kind === "new-worktree"` is the only new-worktree host
today. M2 task 1 lifts that host: `index.tsx` renders `NewWorktreeDialog` for a `newWorktree` state
(then opens the session dialog with `locationId` as `Sidebar` does, firstPrompt included). The project is
the selected worktree's, else the only project; with several projects and no selection the link is
hidden (spec scenario 6 says "selected (or only)"). Rejected: a project chooser inside the picker
(redesigning the New worktree dialog is out of scope).

## R7. Session count source
Decision: `snapshot.sessions.filter(s => s.locationId === location.id).length`, the snapshot the
sidebar already holds (Assumptions). No new API.

## R8. Keyboard model in the Picker
Decision: focus stays in the search box; Down/Up move the selected row (`aria-activedescendant`
style via `aria-selected` on rows), Enter is Next. This gives SC-003 (type, Enter, no pointer).
Rejected: roving focus into rows (extra Tab stops, breaks type-to-filter).

## R9. Locales
`REAL_LOCALES` is `en` and `pl`; both catalogs get the keys; `tests/i18n` parity and the pseudo
spec check them.
