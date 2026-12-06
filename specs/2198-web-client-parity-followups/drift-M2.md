# Plan drift, M2

One line per changed file the tasks of M2 do not name. Paths are repo-relative.

| Path | Reason |
|---|---|
| `apps/client/e2e/terminal.spec.ts` | T011: the extended e2e (named `e2e/terminal.spec.ts`; `plan-drift.sh` does not read `.ts` names). |
| `apps/client/src/features/session/SessionContent.tsx` | T015: reads the kept store and passes the daemon status. |
| `apps/client/src/features/session/TerminalPanes.tsx` | T015: `daemonStatus` in place of `online`. |
| `apps/client/src/features/session/keptTerminals.ts` | T015: the kept list as a zustand store that disposes what it drops. |
| `apps/client/src/features/terminal/TerminalView.web.tsx` | T014: attach and detach a registry terminal. |
| `apps/client/src/features/terminal/terminalRegistry.ts` | T013: the new registry. |
| `apps/client/tests/session/errors.test.ts` | T012: new. |
| `apps/client/tests/terminal/terminalRegistry.test.ts` | T012: new. |
| `apps/client/src/features/terminal/TerminalView.tsx` | The native view's props type takes `daemonStatus` in place of `online` (T014/T015 change the prop). |
| `apps/client/src/i18n/en.json` | `terminal.daemonNeedsUpdate` (T015 strings, en). |
| `apps/client/src/i18n/pl.json` | `terminal.daemonNeedsUpdate` (T015 strings, pl). |
| `apps/client/src/features/shell/signOut.ts` | Sign-out calls `resetKeptTerminals`, which disposes the registry (T013). |
| `apps/client/tests/support/resetSidebarState.js` | The Jest setup also resets the kept terminals and the registry before each component test, since both are module-level. |
| `apps/client/tests/session/keptTerminals.test.ts` | T012: store tests added beside the existing `showTerminal` tests. |
| `apps/client/tests/session/TerminalView.test.tsx` | T012: needs-update and keep-across-unmount tests; `online` becomes `daemonStatus`. |
| `apps/client/src/features/sidebar/SnapshotProvider.tsx` | Review A round 1 F3: prunes kept terminals from a snapshot subscription, so an ended session is pruned on any page, not only while SessionContent is mounted (T015). |

T010: no fixture change shipped (D9 in the ledger). T016: `src/components/AppDialog.tsx` is untouched (D10).
