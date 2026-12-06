# Plan drift, M2

One line per changed file the tasks of M2 do not name. Paths are repo-relative.

| Path | Reason |
|---|---|
| `apps/client/src/features/terminal/TerminalView.tsx` | The native view's props type takes `daemonStatus` in place of `online` (T014/T015 change the prop). |
| `apps/client/src/i18n/en.json` | `terminal.daemonNeedsUpdate` (T015 strings, en). |
| `apps/client/src/i18n/pl.json` | `terminal.daemonNeedsUpdate` (T015 strings, pl). |
| `apps/client/src/features/shell/signOut.ts` | Sign-out calls `resetKeptTerminals`, which disposes the registry (T013). |
| `apps/client/tests/support/resetSidebarState.js` | The Jest setup also resets the kept terminals and the registry before each component test, since both are module-level. |
| `apps/client/tests/session/keptTerminals.test.ts` | T012: store tests added beside the existing `showTerminal` tests. |
| `apps/client/tests/session/TerminalView.test.tsx` | T012: needs-update and keep-across-unmount tests; `online` becomes `daemonStatus`. |

T010: no fixture change shipped (D9 in the ledger). T016: `src/components/AppDialog.tsx` is untouched (D10).
