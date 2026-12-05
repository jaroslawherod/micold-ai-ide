# Plan drift, M5g2

- Review A r1 F1: the other of two panes now opens its session on a pointer press on it or a key typed into it, not on its textarea taking focus (the browser gives that focus back when the window is focused again); a pane whose `focus` turns false gives the keyboard up (`terminal.blur()`). Review A r1 F3: no side by side in the narrow layout (`SessionContent` takes `wide`). Neither changes the design (plan.md *M5g2 design*) beyond these details.

## Unplanned paths

- `plan-drift.sh` does not match `ts`/`tsx`, `json` or `md`, so the client paths it reports are recorded here. Most are named by T152-T154 in tasks.md (`openLink.ts`, `TerminalView.web.tsx`, `TerminalPanes.tsx`, `SessionContent.tsx`, `en.json`, `pl.json`, `openLink.test.ts`, `TerminalView.test.tsx`, `Switching.test.tsx`, `terminal.spec.ts`, `docs/user-guide/web-client.md`, `scripts/client/bundle-check.mjs`).
- `apps/client/app/(app)/index.tsx`: passes `onOpenSession` (named in T153's prose only) and, after review A r1 F3, `wide` to `SessionContent`.
- `apps/client/package.json`, `pnpm-lock.yaml`: the `@xterm/addon-web-links` 0.12.0 pin (T151 design, T152).
- `scripts/tests/bundle-check.test.sh`: its fixture lists the newly allowed addon (T153's bundle-check change).
- `apps/client/src/features/terminal/TerminalView.tsx`: the shared props type gains `onFocusIn` (T153), documented there; the native view ignores it.

## Recorded at close-out

`plan-drift.sh M5g2 ba9aa6c^ ba9aa6c` (PR #2135) found these paths unrecorded. The PR was reviewed and merged; each path served the milestone's own tasks, so none is unbuilt or unplanned behaviour.

| Path | Drift | Reason |
|---|---|---|
| `apps/client/app/(app)/index.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/e2e/terminal.spec.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `apps/client/src/features/session/SessionContent.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/features/session/TerminalPanes.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/features/terminal/TerminalView.web.tsx` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/src/platform/openLink.ts` | unplanned | implementation file the milestone's tasks needed but did not name |
| `apps/client/tests/platform/openLink.test.ts` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `apps/client/tests/session/Switching.test.tsx` | unplanned | test of the milestone's behaviour, or a test harness it needed |
| `apps/client/tests/session/TerminalView.test.tsx` | unplanned | test of the milestone's behaviour, or a test harness it needed |
