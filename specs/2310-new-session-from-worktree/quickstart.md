# Quickstart: 2310

Run from `apps/client`.

## A. Automated
- `pnpm test tests/session tests/components tests/sidebar` (jest, with `--coverage` to see diff coverage).
- `pnpm web:export:mock && pnpm e2e e2e/new-session-row.spec.ts e2e/new-session-picker.spec.ts`; confirm both fail on `origin/main` (`git stash`-free: run them on a checkout of main's `dist-mock`).

## B. Visual pass (chromium, light and dark)
1. Expand a project; hover a worktree row: the (+) shows beside Changes; press it: Details opens on that worktree, no scroll at 1280x720.
2. Header shows project / worktree, branch, daemon; Change returns to the Picker with it selected.
3. Agent row: select Terminal (mode and prompt vanish), then Claude Code (Auto, hint, Bypass asks).
4. Drawer New session: Recent first, groups with daemon names, counts, a missing worktree greyed with its status; type a branch, Down, Enter, Start.
5. Tab to a row, Shift+F10, Enter on New session; phone width: dialog scrolls, not clipped.
