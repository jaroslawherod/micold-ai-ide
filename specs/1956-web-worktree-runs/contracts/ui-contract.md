# UI contract: Web client worktree runs

No protocol or API contract changes (FR-010). These are the client's user-facing contracts.

## URL

`?runs=<LocationId>` on the home screen. An unknown or removed location shows the list (as for `changes`).
Reload and Back/Forward restore the view.

## Badge (`RunCountBadge`)

Props: `{ count: number; onPress(): void; testID?: string }`. Renders nothing when `count < 2`.
Role `button`; label `runs.badge.open` ("Open runs, {count} running in parallel"). Visible text is the number.
Pressing it opens the Runs view and never the card's Changes or the sidebar's row selection.
On the card it sits in the header corner outside the card's full-card button; session lines keep height 32.

## Runs screen (`RunsView`)

- Header: back arrow (history up), title `runs.title` with project and worktree name.
- Scope note, always visible (`runs.scope`): lists sessions the daemon is tracking now; older sessions and sandbox state are not shown.
- Group `runs.group.running` ("Running in parallel") and `runs.group.notRunning` ("Not running"), each with its count and its own empty line.
- Empty worktree: `runs.empty` and a "New session" action (existing `NewSessionDialog` for that location).
- Run row: state indicator, name, kind, effort when present, state text, the attention marker exactly as on the Overview; error rows carry the word "Error" and an error icon. Unavailable rows carry `runs.unavailable`; open and end are disabled.
- Row actions: open (the row, role `button`, as `overview.openSession`); End (running, available rows only) opens `EndSessionDialog`.
- Keyboard: rows and actions reachable by Tab, activated by Enter/Space, focus ring as elsewhere. Narrow screens: one column, scrolling list.

## Messages

All under `runs.*` in `en.json` and `pl.json`: title, scope, group.running, group.notRunning, empty,
newSession, kind.structured, kind.terminal, effort, unavailable, end, badge.open, row label. Parity is
enforced by a new `runs.*` case in `tests/i18n/catalog.test.ts`.
