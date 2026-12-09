# Research: 2310 new session from a worktree

## R1. Where the row action lives
Decision: an `IconAction` (`icon="plus"`, `tabbable={false}`, `testID="location-new-session"`) in
`WorktreeRowContent`, rendered BEFORE `location-changes` (it is the row's primary action), fed by a new
`onNewSession(row)` prop, like `onOpenChanges`/`onOpenSetup`. TreeView's Shift+F10 focuses only the row's
first action (`TreeView.tsx:210`, `querySelector(ROW_ACTION)`) and all row actions are `tabbable={false}`,
so first position is what makes the action keyboard-reachable; no new key code. Jest case: a row with both
actions, Shift+F10 then Enter starts New session.
Rejected for the keyboard route: arrow/Tab movement between row actions in TreeView (new key model for
every tree, out of scope).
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
Rejected: a larger `maxHeight` alone (does not fit 720 px with the new rows); a two-column layout (breaks phone
width and RTL, doubles the layout cases).

## R6. "+ New worktree…" from the drawer
Decision: optional prop `onNewWorktree(project: Project)` on the dialog (`NewWorktreeDialog` takes a
required `project`). The drawer's New session is hosted in `app/(app)/index.tsx` (`overviewDialog`) and
`app/(app)/settings.tsx` (line 49, Picker step), not in `Sidebar`, whose own `dialog.kind === "new-worktree"`
is the only new-worktree host today. M2 task 1 lifts that host into both: each renders `NewWorktreeDialog`
for a `newWorktree` state (then opens the session dialog with `locationId`, i.e. on Details, as `Sidebar`
does, firstPrompt included). Any host that passes no `onNewWorktree` gets no link (jest case). The project is
the selected worktree's, else the only project; with several projects and no selection the link is
hidden (spec scenario 6 says "selected (or only)"). Rejected: a project chooser inside the picker
(redesigning the New worktree dialog is out of scope).

## R7. Session count source
Decision: `snapshot.sessions.filter(s => s.locationId === location.id).length`, the snapshot the
sidebar already holds (Assumptions). No new API.
Rejected: a count field from the daemon (protocol change, spec Assumptions rule it out).

## R8. Keyboard model in the Picker
Decision: focus stays in the search box; Down/Up move the selected row (`aria-activedescendant`
style via `aria-selected` on rows), Enter is Next. This gives SC-003 (type, Enter, no pointer).
Rejected: roving focus into rows (extra Tab stops, breaks type-to-filter).

## R9. Locales
`REAL_LOCALES` is `en` and `pl`; both catalogs get the keys; `tests/i18n` parity and the pseudo
spec check them.
Rejected: English-only keys with a fallback (parity test fails, Polish users see mixed text).
