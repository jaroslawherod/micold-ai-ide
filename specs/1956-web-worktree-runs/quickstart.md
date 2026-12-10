# Quickstart: Web client worktree runs

## A. Automated

```bash
export PATH="$HOME/.cargo/bin:$PATH"
mise run client-test                   # lint, typecheck, Jest with coverage
mise run gate                          # Rust side, before pushing (no crate changes here)
```
Expect: runs grouping, history, badge, card geometry and i18n parity tests pass (`apps/client/tests/runs`, `tests/navigation`, `tests/overview`, `tests/sidebar`, `tests/i18n`).

## B. Visual pass (mock fixture; Chromium, Firefox, Safari; desktop and phone width)

1. Start the client on the mock fixture (extended by this feature with one six-session worktree) holding two working, one waiting, one idle, one error and one stopped session.
2. The Overview card and sidebar row show a badge `3`; session lines keep their height.
3. Press the badge: the Runs screen opens (URL `?runs=`); group 1 has 3 rows, group 2 has 3; the error row is marked.
4. Finish a working session: its row moves to group 2 within 2 s and the badge reads `2`; at one running the badge disappears.
5. Open a session from a row, press Back: Runs returns. End a running session: confirm dialog, then the row moves to group 2.
6. Take the daemon offline: its rows show unavailable, cannot be opened or ended, and the badge is gone.
7. Keyboard only: Tab to the badge, Enter, Tab through rows, Enter opens; a screen reader reads each row with its state.
8. Switch to Polish: no missing text. No text mentions sandbox state or past provider sessions.
